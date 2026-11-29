//! Image-node section dispatch — Search / Generate popover toggles,
//! search submit / result select, generate lifecycle, and the
//! local-asset Relink intent (TS `image-section.tsx` +
//! `image-search-popover.tsx` + `image-generate-popover.tsx`).
//!
//! The state machine itself is shared with the web host in
//! `op_editor_core::host_image_panel_transitions`; what stays here is
//! the platform glue — popover-input selection drag, chrome-input blur,
//! the property-focus commit, and the layout-scene-backed hit-test.

use super::WidgetHostNative;
use op_editor_core::host_image_panel_transitions as image_ops;
use op_editor_ui::widgets::image_panel_flow::{
    self as panel_flow, ImagePanelKeyOp, ImagePopoverPressOutcome,
};
use op_editor_ui::Point2D;

impl WidgetHostNative {
    pub(in crate::widget_host) fn toggle_image_search_popover(&mut self) {
        self.toggle_image_popover_kind(false);
    }

    pub(in crate::widget_host) fn toggle_image_generate_popover(&mut self) {
        self.toggle_image_popover_kind(true);
    }

    fn toggle_image_popover_kind(&mut self, generate: bool) {
        let opening = if generate {
            !self.editor_state.editor_ui.image_panel.generate_open
        } else {
            !self.editor_state.editor_ui.image_panel.search_open
        };
        let seed = image_ops::selected_image_seed(&self.editor_state, generate);
        self.clear_image_input_selection_drag();
        if opening {
            self.blur_text_inputs_on_blank_press();
        }
        if generate {
            image_ops::apply_image_generate_toggle(
                &mut self.editor_state,
                opening,
                seed,
                self.now_ms,
            );
        } else {
            image_ops::apply_image_search_toggle(
                &mut self.editor_state,
                opening,
                seed,
                self.now_ms,
            );
        }
        self.commit_image_tile_scale_focus_if_any();
        image_ops::close_other_property_popovers_for_image(&mut self.editor_state.editor_ui);
    }

    pub(in crate::widget_host) fn run_image_search(&mut self) {
        image_ops::run_image_search(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn select_image_search_result(&mut self, index: usize) {
        if let Some(url) = image_ops::image_search_result_url(&self.editor_state, index) {
            self.commit_popover_image_src(&url);
        }
    }

    pub(in crate::widget_host) fn run_image_generate(&mut self) {
        image_ops::run_image_generate(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn apply_generated_image(&mut self) {
        if let Some(url) = image_ops::generated_preview_url(&self.editor_state) {
            self.commit_popover_image_src(&url);
        }
    }

    fn commit_popover_image_src(&mut self, url: &str) {
        self.write_selected_image_src(url);
        self.clear_image_input_selection_drag();
        self.editor_state.editor_ui.image_panel.close_popovers();
    }

    pub(in crate::widget_host) fn retry_image_generate(&mut self) {
        image_ops::retry_image_generate(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn open_image_gen_settings(&mut self) {
        self.clear_image_input_selection_drag();
        image_ops::open_image_gen_settings(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn write_selected_image_src(&mut self, src: &str) {
        if !self.collab_allows_document_mutation(
            op_editor_core::CollabDocumentMutation::Unsupported(
                op_editor_core::CollabUnsupportedFeature::ExternalAssets,
            ),
        ) {
            return;
        }
        if image_ops::write_selected_image_src(&mut self.editor_state, src) {
            self.mark_dirty();
        }
    }

    fn run_image_key_op(&mut self, op: ImagePanelKeyOp) -> bool {
        let effect = panel_flow::apply_key_op(&mut self.editor_state, op, self.now_ms);
        if effect.changed {
            self.mark_dirty();
        }
        effect.consumed
    }

    pub(in crate::widget_host) fn apply_image_panel_text(&mut self, c: char) -> bool {
        self.run_image_key_op(ImagePanelKeyOp::Text(c))
    }

    pub(in crate::widget_host) fn apply_image_panel_backspace(&mut self) -> bool {
        self.run_image_key_op(ImagePanelKeyOp::Backspace)
    }

    pub(in crate::widget_host) fn apply_image_panel_delete(&mut self) -> bool {
        self.run_image_key_op(ImagePanelKeyOp::Delete)
    }

    pub fn apply_image_panel_caret(&mut self, forward: bool, extend: bool) -> bool {
        self.run_image_key_op(ImagePanelKeyOp::Caret { forward, extend })
    }

    pub fn apply_image_panel_edge(&mut self, end: bool, extend: bool) -> bool {
        self.run_image_key_op(ImagePanelKeyOp::Edge { end, extend })
    }

    pub(in crate::widget_host) fn apply_image_panel_select_all(&mut self) -> bool {
        self.run_image_key_op(ImagePanelKeyOp::SelectAll)
    }

    pub(in crate::widget_host) fn apply_image_panel_send(&mut self) -> bool {
        let (consumed, dirty) = panel_flow::apply_send(&mut self.editor_state);
        if dirty {
            self.mark_dirty();
        }
        consumed
    }

    pub(in crate::widget_host) fn close_image_popovers_for_higher_overlay(&mut self) -> bool {
        self.clear_image_input_selection_drag();
        if self.editor_state.editor_ui.image_fill_popover_open {
            self.commit_image_tile_scale_focus_if_any();
        }
        let changed = image_ops::close_image_popovers_for_higher_overlay(&mut self.editor_state);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    pub(in crate::widget_host) fn dismiss_image_popovers_on_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !panel_flow::popovers_open(&self.editor_state) {
            return false;
        }
        self.refresh_layout_scene();
        let rect = self.property_rect(viewport_width, viewport_height);
        match panel_flow::press_open_popovers(
            &mut self.editor_state,
            self.image_input_geometry.as_ref(),
            rect,
            Point2D::new(x, y),
        ) {
            ImagePopoverPressOutcome::PropertyAction(action) => self.apply_property_action(action),
            ImagePopoverPressOutcome::BeginInputDrag { kind, offset } => {
                self.begin_image_input_selection_drag(kind, offset);
            }
            ImagePopoverPressOutcome::Swallow => {}
            ImagePopoverPressOutcome::Dismissed => {
                self.clear_image_input_selection_drag();
                self.mark_dirty();
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::widget_host::CursorHint;
    use op_editor_core::image_panel_state::{ImageGeneratePhase, ImageSearchHit};
    use op_editor_core::EditorState;
    use op_editor_ui::widgets::{PropertyPanel, PropertyPanelAction as A};
    use std::sync::Arc;

    fn host_with_image_selected() -> crate::widget_host::WidgetHostNative {
        let mut host = crate::widget_host::WidgetHostNative::new();
        let mut state = EditorState::sample();
        let _ = state.insert_image_node_at_viewport("Hero photo", "https://x/y.png");
        *host.editor_state_mut() = state;
        host
    }

    #[test]
    fn toggle_search_seeds_query_from_node_name() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageSearchPopover);
        let panel = &host.editor_state().editor_ui.image_panel;
        assert!(panel.search_open);
        assert_eq!(panel.search_query.text(), "Hero photo");
        assert!(!panel.search_has_searched);
        // Toggle again closes + clears transients.
        host.apply_property_action(A::ToggleImageSearchPopover);
        assert!(!host.editor_state().editor_ui.image_panel.search_open);
    }

    #[test]
    fn run_search_raises_epoch_and_loading() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageSearchPopover);
        let before = host.editor_state().editor_ui.image_panel.search_epoch;
        host.apply_property_action(A::RunImageSearch);
        let panel = &host.editor_state().editor_ui.image_panel;
        assert!(panel.search_loading);
        assert!(panel.search_has_searched);
        assert_eq!(panel.search_epoch, before + 1);
        // While loading, re-submit is a no-op (TS disables button).
        let epoch = panel.search_epoch;
        host.apply_property_action(A::RunImageSearch);
        assert_eq!(
            host.editor_state().editor_ui.image_panel.search_epoch,
            epoch
        );
    }

    #[test]
    fn selecting_a_result_writes_src_and_closes() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageSearchPopover);
        host.editor_state_mut()
            .editor_ui
            .image_panel
            .search_results
            .push(ImageSearchHit {
                id: "1".into(),
                thumb_data_url: Arc::new("data:image/png;base64,AA==".into()),
                attribution: String::new(),
            });
        host.apply_property_action(A::SelectImageSearchResult(0));
        let node = host.editor_state().selected_node().expect("image");
        let jian_ops_schema::node::PenNode::Image(image) = node else {
            panic!("image node expected");
        };
        assert_eq!(image.src, "data:image/png;base64,AA==");
        assert!(!host.editor_state().editor_ui.image_panel.search_open);
        // The write is undoable (commit_history ran).
        assert!(host.editor_state_mut().undo());
        let node = host.editor_state().selected_node();
        if let Some(jian_ops_schema::node::PenNode::Image(image)) = node {
            assert_eq!(image.src, "https://x/y.png");
        }
    }

    #[test]
    fn generate_gates_on_configured_profile() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageGeneratePopover);
        host.apply_property_action(A::RunImageGenerate);
        // No profile → stays idle (UI shows the not-configured view).
        assert_eq!(
            host.editor_state().editor_ui.image_panel.generate_phase,
            ImageGeneratePhase::Idle
        );
        // Configure a profile → generation kicks off.
        let id = host
            .editor_state_mut()
            .editor_ui
            .agent_settings
            .add_image_gen_profile();
        if let Some(p) = host
            .editor_state_mut()
            .editor_ui
            .agent_settings
            .image_gen_profiles
            .iter_mut()
            .find(|p| p.id == id)
        {
            p.api_key = "sk-test".into();
        }
        host.apply_property_action(A::RunImageGenerate);
        let panel = &host.editor_state().editor_ui.image_panel;
        assert_eq!(panel.generate_phase, ImageGeneratePhase::Loading);
        assert_eq!(panel.generate_epoch, 1);
    }

    #[test]
    fn open_settings_routes_to_images_tab() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageGeneratePopover);
        host.apply_property_action(A::OpenImageGenSettings);
        assert!(host.editor_state().editor_ui.agent_settings_open);
        assert_eq!(
            host.editor_state().editor_ui.agent_settings.tab,
            op_editor_core::agent_settings::AgentSettingsTab::Images
        );
        assert!(!host.editor_state().editor_ui.image_panel.generate_open);
    }

    #[test]
    fn relink_queues_the_file_action() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::RelinkImage);
        assert_eq!(
            host.editor_state().editor_ui.pending_file_action,
            Some(op_editor_core::editor_ui_state::FileAction::RelinkImage)
        );
    }

    #[test]
    fn popover_keystrokes_route_into_the_open_input() {
        let mut host = host_with_image_selected();
        assert!(!host.apply_image_panel_text('x'));
        host.apply_property_action(A::ToggleImageSearchPopover);
        host.editor_state_mut()
            .editor_ui
            .image_panel
            .search_query
            .set_text("");
        assert!(host.apply_image_panel_text('c'));
        assert!(host.apply_image_panel_text('a'));
        assert!(host.apply_image_panel_backspace());
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .text(),
            "c"
        );
        // Enter submits the search.
        host.editor_state_mut().ui.text_editing =
            Some(op_editor_core::NodeId::new("independently-stale-text-edit"));
        let epoch = host.editor_state().editor_ui.image_panel.search_epoch;
        assert!(host.apply_send());
        assert!(host.editor_state().editor_ui.image_panel.search_loading);
        assert_eq!(
            host.editor_state().editor_ui.image_panel.search_epoch,
            epoch + 1
        );
    }

    #[test]
    fn popover_input_supports_middle_edit_delete_and_select_all() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageSearchPopover);
        let input = &mut host.editor_state_mut().editor_ui.image_panel.search_query;
        input.set_text("abcd");
        input.set_caret(2, 0);

        assert!(host.apply_image_panel_text('你'));
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .text(),
            "ab你cd"
        );
        assert!(host.apply_image_panel_backspace());
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .text(),
            "abcd"
        );
        assert!(host.apply_image_panel_delete());
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .text(),
            "abd"
        );

        assert!(host.apply_select_all());
        assert!(host.apply_image_panel_text('x'));
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .text(),
            "x"
        );

        let input = &mut host.editor_state_mut().editor_ui.image_panel.search_query;
        input.set_text("a你b");
        input.set_caret("a你b".len(), 0);
        assert!(host.apply_image_panel_caret(false, true));
        assert!(host.apply_image_panel_caret(false, true));
        assert_eq!(host.input_copy_text().as_deref(), Some("你b"));
        assert_eq!(host.input_cut_text().as_deref(), Some("你b"));
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .text(),
            "a"
        );
    }

    #[test]
    fn open_popover_owns_shortcuts_and_blurs_stale_chat_focus() {
        let mut host = host_with_image_selected();
        host.editor_state_mut().chat.focused = true;
        host.apply_property_action(A::ToggleImageSearchPopover);
        assert!(!host.editor_state().chat.focused);
        assert!(host.input_active_pub());

        let selected = host.editor_state().selection.anchor.clone();
        assert!(host.apply_delete(), "Delete is consumed by the query");
        assert_eq!(host.editor_state().selection.anchor, selected);
        assert!(host.editor_state().selected_node().is_some());

        // Native menu accelerators call these host methods directly instead
        // of passing through DesktopApp's keydown guard. They must still not
        // mutate history while the query owns the keyboard.
        let snapshot = host.editor_state().snapshot_for_history();
        host.editor_state_mut().history_push_past(snapshot);
        let past_len = host.editor_state().history.past.len();
        assert!(!host.apply_undo());
        assert_eq!(host.editor_state().history.past.len(), past_len);
    }

    #[test]
    fn hidden_generate_view_does_not_expose_stale_text_selection() {
        let mut host = host_with_image_selected();
        host.editor_state_mut().chat.focused = true;
        host.editor_state_mut().chat.set_input_text("stale chat");
        host.editor_state_mut().chat.input.select_all();
        host.editor_state_mut().editor_ui.image_panel.generate_open = true;

        assert!(host.input_active_pub());
        assert!(host.input_copy_text().is_none());
        assert_eq!(host.editor_state().chat.input.text(), "stale chat");
    }

    #[test]
    fn image_popover_beats_and_clears_stale_git_focus() {
        let mut host = host_with_image_selected();
        {
            let git = &mut host.editor_state_mut().editor_ui.git_panel;
            git.open = true;
            git.commit_focused = true;
            git.commit_input.set_text("commit message");
        }
        host.apply_property_action(A::ToggleImageSearchPopover);
        assert!(!host.editor_state().editor_ui.git_panel.commit_focused);

        // Even an independently stale bit cannot split text routing from the
        // clipboard/IME resolver: the painted image overlay wins.
        host.editor_state_mut().editor_ui.git_panel.commit_focused = true;
        assert!(host.apply_text('x'));
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .text(),
            "Hero photox"
        );
        assert_eq!(
            host.editor_state().editor_ui.git_panel.commit_input.text(),
            "commit message"
        );

        host.editor_state_mut()
            .editor_ui
            .image_panel
            .search_query
            .set_text("query");
        assert!(host.apply_select_all());
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .search_query
                .highlight_range(),
            Some((0, 5))
        );
        assert!(
            host.editor_state()
                .editor_ui
                .git_panel
                .commit_input
                .highlight_range()
                .is_none(),
            "stale Git focus must not win Cmd+A"
        );
    }

    #[test]
    fn unconfigured_generate_view_swallows_keys_without_editing_hidden_prompt() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageGeneratePopover);
        let before = host
            .editor_state()
            .editor_ui
            .image_panel
            .generate_prompt
            .text()
            .to_owned();

        assert!(!host.text_input_focus_active());
        assert!(host.apply_text('x'));
        assert!(host.apply_backspace());
        assert!(host.apply_delete());
        assert_eq!(
            host.editor_state()
                .editor_ui
                .image_panel
                .generate_prompt
                .text(),
            before
        );
    }

    #[test]
    fn image_search_input_uses_text_cursor() {
        let mut host = host_with_image_selected();
        host.apply_property_action(A::ToggleImageSearchPopover);
        let viewport_w = 1200.0;
        let viewport_h = 800.0;
        let property_rect = host.property_rect(viewport_w, viewport_h);
        let panel = PropertyPanel::for_selection(host.editor_state()).expect("property panel");
        let caret = panel
            .image_popover_input_caret_rect(property_rect)
            .expect("search caret");
        assert_eq!(
            host.cursor_hint(
                caret.origin.x + 0.5,
                caret.origin.y + caret.size.y / 2.0,
                viewport_w,
                viewport_h,
            ),
            CursorHint::Text
        );
    }
}
