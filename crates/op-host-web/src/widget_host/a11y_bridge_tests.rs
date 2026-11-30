use super::*;
use op_editor_ui::accessibility::node_id;
use op_editor_ui::accessibility_regions::{AI_CHAT_WIDGET_ID, CANVAS_WIDGET_ID};
use op_editor_ui::widgets::{WidgetId, ROOT_WIDGET_ID};

fn host() -> WidgetHost {
    WidgetHost::new()
}

#[test]
fn tree_includes_always_present_regions() {
    let mut h = host();
    let update = h.accessibility_tree_update(1280.0, 800.0);
    let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
    assert!(ids.contains(&node_id(ROOT_WIDGET_ID)));
    assert!(ids.contains(&node_id(WidgetId::new(5000))), "top bar");
    assert!(
        ids.contains(&node_id(WidgetId::new(CANVAS_WIDGET_ID))),
        "canvas"
    );
    assert!(
        ids.contains(&node_id(WidgetId::new(AI_CHAT_WIDGET_ID))),
        "chat"
    );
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
    h.editor_state.chat.focused = true;
    let update = h.accessibility_tree_update(1280.0, 800.0);
    assert_eq!(update.focus, node_id(WidgetId::new(AI_CHAT_WIDGET_ID)));
}

#[test]
fn a11y_action_on_chat_focuses_input() {
    let mut host = host();
    host.set_now_ms(1234);
    let changed = host.apply_a11y_action(AI_CHAT_WIDGET_ID, true);
    assert!(changed);
    assert!(host.editor_state.chat.focused);
}

#[test]
fn a11y_focus_on_canvas_blurs_chat() {
    let mut host = host();
    host.editor_state.chat.focused = true;
    let changed = host.apply_a11y_action(CANVAS_WIDGET_ID, true);
    assert!(changed);
    assert!(!host.editor_state.chat.focused);
}

#[test]
fn a11y_action_on_unknown_region_is_noop() {
    let mut host = host();
    assert!(!host.apply_a11y_action(99999, true));
}

#[test]
fn a11y_set_tool_switches_tool_and_closes_shape_picker() {
    let mut host = host();
    host.editor_state.editor_ui.shape_picker.open = true;
    host.a11y_set_tool(op_editor_core::Tool::Frame);
    assert_eq!(host.editor_state.tool, op_editor_core::Tool::Frame);
    assert!(!host.editor_state.editor_ui.shape_picker.open);
    assert!(host.editor_state_dirty);
}

#[test]
fn a11y_focus_chat_input_focuses_and_clears_selections() {
    let mut host = host();
    host.set_now_ms(1234);
    host.editor_state.chat.set_input_text("hello");
    host.editor_state.chat.select_all_input(0);
    host.a11y_focus_chat_input();
    let chat = &host.editor_state.chat;
    assert!(chat.focused);
    assert!(chat.input.highlight_range().is_none());
    assert!(chat.transcript_selection.is_none());
    assert_eq!(chat.input.next_blink_flip_ms(1234), 1734);
}

#[test]
fn collapsed_sidebar_drops_layer_panel_region() {
    let mut h = host();
    h.editor_state.editor_ui.sidebar_open = false;
    let update = h.accessibility_tree_update(1280.0, 800.0);
    let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
    assert!(
        !ids.contains(&node_id(WidgetId::new(1000))),
        "layer panel hidden"
    );
}

#[test]
fn layer3_canvas_scene_nodes_mirror_into_spatial_aria_and_select_on_action() {
    let mut h = WidgetHost::new();
    h.editor_state = op_editor_core::EditorState::sample();
    h.mark_dirty();

    let update = h.accessibility_tree_update(1280.0, 800.0);
    let canvas_id = node_id(WidgetId::new(CANVAS_WIDGET_ID));
    let (_, canvas_node) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == canvas_id)
        .expect("canvas node present");
    assert!(!canvas_node.children().is_empty());
    let target = canvas_node.children()[0];

    let mut spatial = crate::a11y_dom::SpatialAriaState::new();
    let patches = spatial.diff(&update, 1.0, 1.0);
    assert!(patches.iter().any(|p| matches!(
        p,
        crate::a11y_dom::SpatialAriaPatch::Create(snap) if snap.id == target
    )));

    assert!(h.apply_a11y_action(target.0, false));
    assert!(h.editor_state.selection.anchor.is_real());
}
