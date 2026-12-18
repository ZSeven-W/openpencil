//! Track M-1 host glue: enter/exit Preview mode, and the canvas ↔
//! device-frame merge animation that plays across the toggle. Split
//! out of the `widget_host.rs` spine (which was already well past the
//! repo's 800-line cap before this file existed) to keep the new
//! addition from growing that debt further.
//!
//! The merge animation's pure state machine
//! (`preview::ModeTransition`) is a sibling concern to
//! `preview::transition::ScreenTransition` (screen-to-screen, INSIDE
//! an active session) — this one bridges canvas (design) mode and
//! device-frame preview mode instead. See that module's doc for the
//! full design (why it reuses `compute_frame_geometry` instead of its
//! own transform, and why content never needs its own fade).

use super::WidgetHostNative;
use op_editor_core::preview_slideshow::PreviewIntent;
use op_editor_ui::widgets::host_dispatch_bridge::ImagePanelHostExt;
use op_editor_ui::widgets::host_surface_bridge::SlideshowHostExt;

impl WidgetHostNative {
    #[cfg(all(test, not(target_os = "windows")))]
    pub(crate) fn preview_scene_for_test(&self) -> op_editor_ui::layout_scene::LayoutScene {
        self.preview
            .as_ref()
            .expect("preview session")
            .preview_scene_for_test()
    }

    /// Whether the canvas is currently in Preview (Play) mode with a
    /// live runtime.
    pub fn preview_active(&self) -> bool {
        self.preview.is_some() && self.editor_state.editor_ui.preview.mode
    }

    pub fn can_space_pan(&self) -> bool {
        match &self.preview {
            Some(preview) => {
                op_editor_ui::widgets::host_canvas_geometry::canvas_preview_active(
                    &self.editor_state,
                ) && !preview.text_input_focused()
            }
            None => !self.input_active(),
        }
    }

    /// Enter Preview (Play) mode: flip the editor flag + build a live
    /// jian runtime from the current document (which is NOT mutated).
    /// Layout is solved per-root from each root frame's own authored
    /// size (mirroring the design canvas), so `canvas_size` no longer
    /// drives the flex solve — it is retained only for API
    /// compatibility; the visible viewport affects paint transform
    /// (pan / zoom / clip), not layout. On a build failure the editor
    /// stays in design mode and the error is recorded in
    /// `preview.warnings`. Returns `true` on success.
    ///
    /// Track M-1: the screen's CURRENT canvas-space rect (before any
    /// state changes below touch it) is captured first so the merge
    /// animation has a real starting point; `initialize_device_preview`
    /// a few lines down needs the session installed to compute the
    /// destination device-frame rect, so this can't be reordered.
    pub fn enter_preview(&mut self, canvas_size: (f32, f32)) -> bool {
        self.enter_preview_intent(canvas_size, PreviewIntent::Auto)
    }

    pub(super) fn enter_preview_intent(
        &mut self,
        canvas_size: (f32, f32),
        intent: PreviewIntent,
    ) -> bool {
        self.enter_preview_with_builder(canvas_size, intent, |state, presenting, now_ms| {
            crate::preview::PreviewSession::enter_with_host_motion_preference(
                &state.doc,
                canvas_size,
                &state.ui.variables.active_theme,
                state.ui.active_page_index,
                state.editor_ui.preserve_authored_geometry,
                presenting,
                std::rc::Rc::new(op_pen_loader::JianTextMeasure::new()),
                op_preview_core::EDITOR_PREVIEW_CAPABILITIES,
                host_motion_preference(state.editor_ui.reduced_motion),
                now_ms,
            )
        })
    }

    pub(in crate::widget_host) fn enter_preview_with_builder(
        &mut self,
        canvas_size: (f32, f32),
        intent: PreviewIntent,
        build: impl FnOnce(
            &op_editor_core::EditorState,
            bool,
            u64,
        )
            -> Result<crate::preview::PreviewSession, crate::preview::PreviewEnterError>,
    ) -> bool {
        // The user changed their mind mid-close: an Exit merge
        // animation was still playing (`self.preview` deliberately
        // kept alive for it — see `exit_preview`'s doc), so finish
        // that teardown synchronously right here instead of waiting
        // for `settle_mode_transition` to notice next frame. Without
        // this, `self.preview.is_some()` below would still be true
        // from the exiting session and this call would silently no-op
        // against stale state (wrong device pick, no re-infer) rather
        // than genuinely re-entering.
        if matches!(
            self.preview_mode_transition.as_ref().map(|t| t.kind()),
            Some(crate::preview::ModeTransitionKind::Exit)
        ) {
            self.finish_exit_teardown();
        }
        // Preview owns the screen even when the runtime build fails. Commit
        // document drafts and release every editor input/capture first so the
        // builder reads the final document and failure cannot strand focus.
        self.prepare_editor_for_preview();
        if self.preview.is_some() {
            return true;
        }
        let slides = intent.resolve(&self.editor_state);
        if matches!(intent, PreviewIntent::Slides(_)) && slides.is_none() {
            return false;
        }
        match build(&self.editor_state, slides.is_some(), self.now_ms) {
            Ok(mut session) => {
                session.bind_asset_source(
                    self.document_epoch,
                    self.editor_state.document_generation(),
                );
                let source_rect = session.framed_root().map(|(_, rect)| {
                    self.doc_rect_to_screen_rect(rect, canvas_size.0, canvas_size.1)
                });
                session.set_now_ms(self.now_ms);
                self.editor_state.start_preview(slides);
                self.editor_state.editor_ui.preview.warnings = session.warnings().to_vec();
                self.preview = Some(session);
                self.initialize_device_preview();
                // A deck presents instead of running interactively: this
                // frames board 0 and takes over the canvas until Esc. It
                // runs after `initialize_device_preview` so the device pick
                // it overrides is the settled one.
                let presenting = self.begin_slideshow(canvas_size);
                // APP MODE: center the viewport on the entry screen (a
                // workbench-mode session has no screen rect, so this is
                // a no-op there).
                if !presenting {
                    let viewport = if self.last_viewport_w > 0.0 && self.last_viewport_h > 0.0 {
                        (self.last_viewport_w, self.last_viewport_h)
                    } else {
                        canvas_size
                    };
                    self.center_preview_entry_if_canvas(viewport);
                }
                // Only a FRAMED entry (Phone/Desktop) has a device
                // silhouette to merge into; plain Canvas-mode preview
                // paints the same scene painter at the canvas's own
                // pan/zoom, so there is nothing to animate toward.
                if let Some(settled) = self.preview_device_frame.as_ref().map(|f| f.frame) {
                    self.preview_mode_transition = Some(crate::preview::ModeTransition::start(
                        crate::preview::ModeTransitionKind::Enter,
                        source_rect,
                        settled,
                        self.now_ms,
                    ));
                } else if let Some(preview) = self.preview.as_mut() {
                    preview.begin_lifecycle(self.now_ms);
                }
                self.mark_dirty();
                true
            }
            Err(message) => {
                // Stay in design mode; surface the failure.
                self.editor_state.editor_ui.preview.mode = false;
                self.editor_state.editor_ui.preview.warnings = vec![format!("preview: {message}")];
                self.mark_dirty();
                false
            }
        }
    }

    fn prepare_editor_for_preview(&mut self) {
        use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;
        self.commit_preview_entry_drafts_shared();

        self.cancel_native_touch_gestures();
        self.cancel_agent_settings_touch_gesture();
        self.blur_text_inputs_on_blank_press();
        self.release_property_keyboard_owner();
        self.close_image_popovers_for_higher_overlay();
        self.dismiss_mobile_surface();

        let figma_owned = self.editor_state.editor_ui.import_source
            == op_editor_core::figma_import_state::ImportSource::Figma
            && (self.editor_state.editor_ui.figma_import_in_progress
                || self.editor_state.editor_ui.figma_import_pages.len() > 1);
        if figma_owned
            && !matches!(
                self.editor_state.editor_ui.pending_file_action,
                Some(op_editor_core::FileAction::FinishFigmaImport(
                    op_editor_core::FigmaImportSelection::Cancel
                ))
            )
        {
            self.editor_state.editor_ui.pending_file_action =
                Some(op_editor_core::FileAction::FinishFigmaImport(
                    op_editor_core::FigmaImportSelection::Cancel,
                ));
        }
        self.cancel_auth_login();
        op_editor_core::host_escape_transitions::close_preview_owned_overlays(
            &mut self.editor_state,
            self.now_ms,
        );
        self.preview_surface_capture = None;
        self.slideshow_cursor = None;
        self.slideshow_press_screen = None;
        self.preview_pressed_pids.clear();
        self.preview_last_doc_by_pid.clear();
        self.mark_dirty();
    }

    /// Exit Preview mode. The document is byte-identical to before
    /// entering (the runtime never touched it). Idempotent.
    ///
    /// Track M-1: when a device frame is on screen, this does NOT drop
    /// the runtime immediately — it starts the reverse merge animation
    /// (device-frame rect → the screen's canvas-space rect) and leaves
    /// `self.preview` alive so there is still a live scene to paint
    /// while it plays. `settle_mode_transition` (called once per frame
    /// from the paint entry point, mirroring the screen-switch
    /// `reconcile` call right above it) does the ACTUAL teardown once
    /// the animation finishes. Calling `exit_preview` again while the
    /// exit animation is already playing is a no-op (idempotent).
    pub fn exit_preview(&mut self) {
        let Some(settled) = self.preview_device_frame.as_ref().map(|f| f.frame) else {
            // No device frame on screen (Canvas-mode preview, or
            // preview was never entered) — nothing to merge back into,
            // so exit immediately exactly as before.
            self.finish_exit_teardown();
            self.mark_dirty();
            return;
        };
        if self.preview.is_none()
            || matches!(
                self.preview_mode_transition.as_ref().map(|t| t.kind()),
                Some(crate::preview::ModeTransitionKind::Exit)
            )
        {
            return; // already out, or already exiting
        }
        let dest_rect = self.preview.as_ref().and_then(|session| {
            session.framed_root().map(|(_, rect)| {
                self.doc_rect_to_screen_rect(rect, self.last_viewport_w, self.last_viewport_h)
            })
        });
        self.preview_mode_transition = Some(crate::preview::ModeTransition::start(
            crate::preview::ModeTransitionKind::Exit,
            dest_rect,
            settled,
            self.now_ms,
        ));
        self.mark_dirty();
    }

    /// Map a DOC-space rect through the canvas's current pan/zoom into
    /// SCREEN space — same formula `canvas_viewport.rs`'s drop-indicator
    /// painter uses (`canvas_origin + pan + doc * zoom`). Track M-1's
    /// merge animation is the only caller outside that widget.
    fn doc_rect_to_screen_rect(
        &self,
        rect: op_editor_ui::Rect,
        viewport_w: f32,
        viewport_h: f32,
    ) -> op_editor_ui::Rect {
        let (cx0, cy0, _cw, _ch) = op_editor_ui::widgets::host_canvas_geometry::editing_region(
            &self.editor_state,
            viewport_w,
            viewport_h,
        );
        let vp = self
            .editor_state
            .editor_ui
            .preview
            .editing_viewport
            .unwrap_or(self.editor_state.viewport);
        op_editor_ui::Rect {
            origin: op_editor_ui::Point2D::new(
                cx0 + vp.pan_x + rect.origin.x * vp.zoom,
                cy0 + vp.pan_y + rect.origin.y * vp.zoom,
            ),
            size: op_editor_ui::Point2D::new(rect.size.x * vp.zoom, rect.size.y * vp.zoom),
        }
    }

    /// Once a Track M-1 merge animation finishes, finalize whichever
    /// direction it was playing: Enter just clears the (by-then
    /// no-op) transition marker; Exit performs the teardown that was
    /// deferred at `exit_preview` time. Called once per frame from the
    /// paint entry point, right alongside the screen-switch
    /// `reconcile` call. A no-op while a transition is still active,
    /// or when none is playing.
    pub(crate) fn settle_mode_transition(&mut self) {
        let Some(transition) = self.preview_mode_transition.as_ref() else {
            return;
        };
        if transition.is_active(self.now_ms) {
            return;
        }
        if transition.kind() == crate::preview::ModeTransitionKind::Exit {
            self.finish_exit_teardown();
        } else {
            let now_ms = self.now_ms;
            if let Some(preview) = self.preview.as_mut() {
                preview.begin_lifecycle(now_ms);
            }
            self.preview_mode_transition = None;
        }
    }

    /// Drop every host-side Preview runtime and its derived interaction state.
    ///
    /// Whole-document replacement uses this synchronously because an exit
    /// merge animation cannot survive a new editor state. The ordinary exit
    /// path also calls it once its deferred animation has finished.
    pub(in crate::widget_host) fn drop_preview_runtime(&mut self) {
        if self.preview.is_some() {
            self.drag = None;
            self.space_pan = false;
        }
        self.preview = None;
        self.clear_device_preview_state();
        self.preview_pressed_pids.clear();
        self.preview_last_doc_by_pid.clear();
        self.preview_surface_capture = None;
        self.slideshow_cursor = None;
        self.slideshow_press_screen = None;
        self.editor_state.editor_ui.exit_preview();
        self.preview_mode_transition = None;
    }

    /// The actual Preview-mode teardown deferred by `exit_preview` —
    /// shared by `settle_mode_transition` (the animation finished on
    /// its own) and `enter_preview` (the user re-opened before it did).
    fn finish_exit_teardown(&mut self) {
        self.editor_state.finish_preview();
        self.drop_preview_runtime();
    }

    /// Whether input should be discarded because a Track M-1 merge
    /// animation is playing — mirrors `PreviewSession::transition_active`'s
    /// "discard, don't queue" rationale: the canvas/device-frame rect is
    /// physically moving, so a tap has no stable target to land on.
    pub(crate) fn mode_transition_active(&self) -> bool {
        self.preview_mode_transition
            .as_ref()
            .is_some_and(|t| t.is_active(self.now_ms))
    }
}

fn host_motion_preference(reduced: bool) -> jian_ops_schema::motion::MotionPreference {
    // The shell mirrors the system setting into `editor_ui.reduced_motion`;
    // the variable stays as a direct override for hosts that do not.
    if reduced || std::env::var("OPENPENCIL_REDUCED_MOTION").ok().as_deref() == Some("1") {
        jian_ops_schema::motion::MotionPreference::Reduced
    } else {
        jian_ops_schema::motion::MotionPreference::Full
    }
}
