//! Primary-button click routing + marquee / layer-drag commit on
//! `WidgetHostNative`. Split out of `keyboard.rs` to honor the
//! 800-line cap.
//!
//! Widget hit-tests run against `EditorState`; canvas marquee
//! hit-tests query the layout-resolved `LayoutScene`. Resolved-scene
//! node ids are wrapped into op-editor-core `NodeId`s before feeding
//! `EditorState` mutators.
//!
//! The chat-panel and LayerPanel click dispatches themselves are
//! host-independent — they live in `op_editor_ui::widgets::
//! chat_click_flow` / `press_flow` and are shared verbatim with the web
//! host; only the platform tail (`mark_dirty`, transcript-cache owner
//! rotation, viewport fits, chat transport) stays here.

use super::WidgetHostNative;
use op_editor_ui::widgets::chat_click_flow::ChatHostAction;
use op_editor_ui::widgets::press_flow::{self, LayerPanelClick};
use op_editor_ui::widgets::AIChatPlaceholder;
use op_editor_ui::Point2D;

impl WidgetHostNative {
    pub(in crate::widget_host) fn apply_chat_model_picker_overlay_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        use op_editor_ui::widgets::floating_panel_hover_flow::ChatModelPickerOverlayProbe;
        let chat_rect = self.ai_chat_rect(viewport_width, viewport_height);
        match op_editor_ui::widgets::host_input_flow::probe_model_picker_press(
            &mut self.editor_state,
            chat_rect,
            Point2D::new(x, y),
        ) {
            ChatModelPickerOverlayProbe::NotClaimed => false,
            ChatModelPickerOverlayProbe::ClosedStale => {
                self.mark_dirty();
                true
            }
            ChatModelPickerOverlayProbe::DispatchClick => {
                let handled = self.apply_click(x, y, viewport_width, viewport_height);
                debug_assert!(handled, "a visible model-picker press must be handled");
                true
            }
        }
    }

    /// Layer drag release → reorder_before/after/into.
    pub(in crate::widget_host) fn commit_layer_drag(
        &mut self,
        d: super::LayerDragState,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if !d.active {
            return false;
        }
        if !self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::NodeMove) {
            return true;
        }
        self.refresh_layout_scene();
        let layer_rect = self.layers_content_rect(viewport_w, viewport_h);
        let Some((source, position, anchor)) =
            op_editor_ui::widgets::host_input_flow::resolve_layer_drag_drop(
                &self.editor_state,
                &self.layout_scene,
                &d.source,
                layer_rect,
                Point2D::new(d.current_x, d.current_y),
            )
        else {
            return self
                .layout_scene
                .active_page()
                .is_some_and(|p| p.find(d.source.as_str()).is_some());
        };
        use op_editor_ui::widgets::DropPosition;
        self.with_doc_history(|s| match position {
            DropPosition::Before => s.reorder_before(source, anchor),
            DropPosition::After => s.reorder_after(source, anchor),
            DropPosition::Into => s.reorder_into(source, anchor),
        });
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn commit_marquee_selection(
        &mut self,
        m: super::MarqueeDragState,
        _viewport_w: f32,
        _viewport_h: f32,
    ) {
        use op_editor_ui::widgets::marquee_flow;
        if !marquee_flow::marquee_dragged(&m) {
            return;
        }
        self.refresh_layout_scene();
        if marquee_flow::commit_marquee_selection(&mut self.editor_state, &self.layout_scene, &m) {
            self.mark_dirty();
        }
    }

    /// Primary-button click — routes to AI chat / Toolbar / Layer.
    pub fn apply_click(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.refresh_layout_scene();
        // AI chat panel sits above canvas — check first.
        if let Some(chat_rect) = self.ai_chat_rect(viewport_width, viewport_height) {
            let panel =
                AIChatPlaceholder::from_editor(&self.editor_state).owned_by(self.chat_panel_owner);
            if let Some(hit) = panel.hit_test(chat_rect, Point2D::new(x, y)) {
                return self.dispatch_chat_click(hit);
            }
        }
        // Click outside the chat panel — blank press for the chat
        // (and every other text input): blur + commit through the
        // central helper so a panel-gap click can't strand a focused
        // input behind this block's early-consume return.
        let was_focused = self.blur_text_inputs_on_blank_press();
        let toolbar_rect = self.toolbar_rect(viewport_width, viewport_height);
        if !self.editor_state.editor_ui.touch_chrome() {
            use op_editor_ui::widgets::floating_panel_hover_flow::{
                press_toolbar, ToolbarPressOutcome,
            };
            if let Some(outcome) =
                press_toolbar(&mut self.editor_state, toolbar_rect, Point2D::new(x, y))
            {
                return match outcome {
                    ToolbarPressOutcome::SetTool(tool) => {
                        self.apply_set_tool(tool);
                        true
                    }
                    ToolbarPressOutcome::Action(action) => self.dispatch_toolbar_action(action),
                    ToolbarPressOutcome::ShapePickerToggled => {
                        self.mark_dirty();
                        true
                    }
                };
            }
        }
        // Panel hits only when sidebar is open.
        if !self.layers_panel_visible() {
            return was_focused;
        }
        let layer_rect = self.layers_content_rect(viewport_width, viewport_height);
        let panel = self.layer_panel();
        if let Some(hit) = panel.hit_test(layer_rect, Point2D::new(x, y)) {
            let mutation = match &hit {
                op_editor_ui::widgets::LayerPanelHit::ToggleHidden(_)
                | op_editor_ui::widgets::LayerPanelHit::ToggleLocked(_) => {
                    Some(op_editor_core::CollabDocumentMutation::Unsupported(
                        op_editor_core::CollabUnsupportedFeature::VisibilityAndLocking,
                    ))
                }
                op_editor_ui::widgets::LayerPanelHit::AddPage
                | op_editor_ui::widgets::LayerPanelHit::DeletePage(_) => {
                    Some(op_editor_core::CollabDocumentMutation::Unsupported(
                        op_editor_core::CollabUnsupportedFeature::PageStructure,
                    ))
                }
                op_editor_ui::widgets::LayerPanelHit::Page(_)
                | op_editor_ui::widgets::LayerPanelHit::Layer(_)
                | op_editor_ui::widgets::LayerPanelHit::ToggleCollapsed(_) => None,
            };
            if mutation.is_some_and(|mutation| !self.collab_allows_document_mutation(mutation)) {
                return true;
            }
            return match press_flow::apply_layer_panel_click(
                &mut self.editor_state,
                hit,
                self.now_ms,
                self.shift_held,
            ) {
                LayerPanelClick::Consumed => true,
                LayerPanelClick::Dirty => {
                    self.mark_dirty();
                    true
                }
                LayerPanelClick::Refit => {
                    self.fit_active_page_after_switch(viewport_width, viewport_height);
                    true
                }
                // Native repaints off the consumed press alone (the web
                // host additionally marks dirty here — see its wrapper).
                LayerPanelClick::SelectionChanged => true,
            };
        }
        // Click hit no chrome — repaint if focus changed.
        was_focused
    }

    fn dispatch_chat_click(&mut self, hit: op_editor_ui::widgets::AIChatHit) -> bool {
        use op_editor_ui::widgets::host_scene_home_flow::{ChatClickDispatch, HostInteractionExt};
        let action = match self.dispatch_chat_click_preamble_shared(hit) {
            ChatClickDispatch::Done(handled) => return handled,
            ChatClickDispatch::HostAction(action) => action,
        };
        match action {
            ChatHostAction::Send => {
                if self.editor_state.editor_ui.chat_composer_only() {
                    self.editor_state.editor_ui.enter_chat_tab();
                }
                self.editor_state.chat.begin_send();
                self.mark_dirty();
                true
            }
            ChatHostAction::ApplyDesignBlock {
                message_index,
                text,
            } => self.apply_chat_design_block(message_index, &text),
            ChatHostAction::RetrySubtask {
                message_index,
                source_index,
            } => {
                self.editor_state
                    .chat
                    .begin_subtask_retry(message_index, source_index);
                self.mark_dirty();
                true
            }
        }
    }
}
