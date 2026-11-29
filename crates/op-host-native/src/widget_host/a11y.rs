//! Accessibility region tree for the native host (#67).
//!
//! The region set / ordering / focus rules and the action routing live in
//! the platform-free `op_editor_ui::accessibility_regions` (shared with
//! the web host's `a11y_bridge.rs`); the tree shape / node-id mapping
//! lives one layer below in `op_editor_ui::accessibility`. This file is
//! only the native geometry hand-off: it reuses the very same
//! `canvas_region` / `*_rect` helpers paint uses, so the a11y tree and
//! the painted frame never drift.

use super::WidgetHostNative;
use op_editor_ui::widgets::host_panel_bridge::A11yHostExt;

impl WidgetHostNative {
    /// Assemble the accessibility tree (including Layer-3 Canvas `SceneNode`s).
    pub fn accessibility_tree_update(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
    ) -> accesskit::TreeUpdate {
        if let Some(tree) = self.try_a11y_kit_primary(viewport_width, viewport_height) {
            return tree;
        }
        self.host_accessibility_tree_update(viewport_width, viewport_height)
    }

    /// Route an accesskit action targeting an editor region or Layer-3 canvas node.
    pub fn apply_a11y_action(&mut self, target: u64, is_focus: bool) -> bool {
        self.host_apply_a11y_action(target, is_focus)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_ui::accessibility::node_id;
    use op_editor_ui::accessibility_regions::{AI_CHAT_WIDGET_ID, CANVAS_WIDGET_ID};
    use op_editor_ui::widgets::{WidgetId, ROOT_WIDGET_ID};

    fn host() -> WidgetHostNative {
        WidgetHostNative::new()
    }

    #[test]
    fn tree_includes_always_present_regions() {
        let mut h = host();
        let update = h.accessibility_tree_update(1280.0, 800.0);
        // Root + at least: top bar, layer panel, canvas, toolbar,
        // chat, status bar (property panel only with a selection).
        let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
        assert!(ids.contains(&node_id(ROOT_WIDGET_ID)));
        assert!(ids.contains(&node_id(WidgetId::new(5000))), "top bar");
        assert!(ids.contains(&node_id(WidgetId::new(4000))), "canvas");
        assert!(ids.contains(&node_id(WidgetId::new(7000))), "chat");
        // Root advertises every emitted child.
        let (_, root) = &update.nodes[0];
        for child in root.children() {
            assert!(
                update.nodes.iter().any(|(id, _)| id == child),
                "root child {child:?} missing a node"
            );
        }
    }

    #[test]
    fn focus_defaults_to_canvas() {
        let mut h = host();
        let update = h.accessibility_tree_update(1280.0, 800.0);
        assert_eq!(update.focus, node_id(WidgetId::new(CANVAS_WIDGET_ID)));
    }

    #[test]
    fn focused_chat_input_takes_focus() {
        let mut h = host();
        h.editor_state_mut().chat.focused = true;
        let update = h.accessibility_tree_update(1280.0, 800.0);
        assert_eq!(update.focus, node_id(WidgetId::new(AI_CHAT_WIDGET_ID)));
    }

    #[test]
    fn a11y_action_on_chat_focuses_input() {
        let mut h = host();
        h.set_now_ms(1234);
        let changed = h.apply_a11y_action(AI_CHAT_WIDGET_ID, true);
        assert!(changed);
        assert!(h.editor_state().chat.focused);
    }

    #[test]
    fn a11y_focus_on_canvas_blurs_chat() {
        let mut h = host();
        h.editor_state_mut().chat.focused = true;
        let changed = h.apply_a11y_action(CANVAS_WIDGET_ID, true);
        assert!(changed);
        assert!(!h.editor_state().chat.focused);
    }

    #[test]
    fn a11y_action_on_unknown_region_is_noop() {
        let mut h = host();
        assert!(!h.apply_a11y_action(99999, true));
    }

    #[test]
    fn collapsed_sidebar_drops_layer_panel_region() {
        let mut h = host();
        h.editor_state_mut().editor_ui.sidebar_open = false;
        let update = h.accessibility_tree_update(1280.0, 800.0);
        let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
        assert!(
            !ids.contains(&node_id(WidgetId::new(1000))),
            "layer panel hidden"
        );
    }

    #[test]
    fn layer3_canvas_scene_nodes_project_under_canvas_and_select_on_a11y_action() {
        let mut h = WidgetHostNative::new();
        h.editor_state = op_editor_core::EditorState::sample();
        h.mark_editor_state_dirty();

        let update = h.accessibility_tree_update(1280.0, 800.0);
        let canvas_id = node_id(WidgetId::new(CANVAS_WIDGET_ID));
        let (_, canvas_node) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == canvas_id)
            .expect("canvas region present");
        assert!(
            !canvas_node.children().is_empty(),
            "Layer-3 canvas SceneNodes must be children of CanvasViewport"
        );
        let first_child = canvas_node.children()[0];
        assert!(op_editor_ui::accessibility_canvas::is_canvas_scene_node_id(
            first_child.0
        ));
        assert!(
            update.nodes.iter().any(|(id, _)| *id == first_child),
            "projected canvas child must exist in update.nodes"
        );

        // Activating the projected Layer-3 canvas node selects it in EditorState.
        assert!(h.apply_a11y_action(first_child.0, false));
        assert!(h.editor_state.selection.anchor.is_real());
    }
}
