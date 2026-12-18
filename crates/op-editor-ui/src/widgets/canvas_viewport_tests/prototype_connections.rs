use super::*;
use crate::widgets::canvas_paint_scene::paint_editor_canvas;
use crate::widgets::property_panel_dispatch::{apply_property_action, PropertyActionContext};
use crate::widgets::PropertyPanelAction;

#[path = "prototype_viewer.rs"]
mod viewer;

fn prototype() -> (EditorState, LayoutScene) {
    let mut state = EditorState::new();
    state.doc.children = serde_json::from_value(serde_json::json!([
        {"type":"frame", "id":"n1", "screen":"/home", "children":[
            {"type":"rectangle", "id":"n2", "events":{
                "onTap":[{"push":"\"/detail\""}, {"pop":null}],
                "onDoubleTap":[{"replace":{"path":"'/detail'"}}]
            }}
        ]},
        {"type":"frame", "id":"detail", "screen":"/detail"}
    ]))
    .unwrap();
    let mut scene = sample_scene();
    let mut detail = SceneNode::leaf("detail", NodeKind::Frame);
    detail.bounds = Rect::xywh(440.0, 0.0, 200.0, 200.0);
    scene.pages[0].children.push(detail);
    (state, scene)
}

fn toggle(state: &mut EditorState) {
    apply_property_action(
        state,
        &PropertyPanelAction::TogglePrototypeConnections,
        PropertyActionContext {
            now_ms: 0,
            resolved_sizing_fallback: None,
            image_adjustment_drag: &mut None,
            effect_radius_drag: &mut None,
        },
    );
}

use crate::widgets::canvas_prototype_connections as wire;
use op_editor_core::{
    prototype::{connections, LinkKind},
    NodeId,
};

fn editable() -> (EditorState, LayoutScene, Rect) {
    let (mut state, mut scene) = prototype();
    state.doc.children[0]=serde_json::from_value(serde_json::json!({"type":"frame","id":"n1","screen":"/home","children":[{"type":"rectangle","id":"n2","events":{"onHoverEnter":[{"toast":"hello"}]}}]})).unwrap();
    state.doc.children.push(
        serde_json::from_value(serde_json::json!({"type":"frame","id":"end","screen":"/end"}))
            .unwrap(),
    );
    let mut last = SceneNode::leaf("end", NodeKind::Frame);
    last.bounds = Rect::xywh(400., 300., 180., 200.);
    scene.pages[0].children.push(last);
    state.set_single_selection(NodeId::new("n2"));
    toggle(&mut state);
    (state, scene, Rect::xywh(10., 20., 900., 600.))
}

#[test]
fn prototype_tooltip_handles_and_annotation_controls_follow_the_current_style() {
    let (mut state, scene, canvas) = editable();
    let label = |state: &EditorState, point| {
        wire::tooltip::hit(state, &scene, canvas, point).map(|(_, key)| key)
    };
    let jump = Point2D::new(210., 107.);
    let note = Point2D::new(210., 133.);
    assert_eq!(label(&state, jump), Some("flow.dragJump"));
    assert_eq!(label(&state, note), Some("flow.dragNote"));
    assert!(wire::press(&mut state, &scene, canvas, note));
    assert_eq!(label(&state, jump), None);
    wire::move_drag(&mut state, 490., 110.);
    wire::release(&mut state, &scene);
    assert!(state.rename_append("Note"));
    assert!(state.rename_commit());
    state.clear_selection();
    state.editor_ui.prototype.selected = connections(state.active_children()).into_iter().next();
    let mut buttons = Vec::new();
    for top in (20..200).step_by(10) {
        for left in (180..500).step_by(5) {
            let point = Point2D::new(left as f32, top as f32);
            if let Some(hit) = wire::tooltip::hit(&state, &scene, canvas, point) {
                if !buttons.contains(&hit) {
                    buttons.push(hit);
                }
            }
        }
    }
    let names: Vec<_> = buttons.iter().map(|button| button.1).collect();
    assert_eq!(
        names,
        ["flow.edit", "flow.solid", "flow.dot", "flow.deleteNote"]
    );
    for (point, key) in &buttons {
        state.editor_ui.prototype.hover = Some(op_editor_core::prototype::PrototypeHover {
            center: (point.x, point.y),
            label: key,
            since_ms: 0,
        });
        let backend = paint(&state, &scene, None);
        assert!(backend
            .round_fills
            .windows(2)
            .any(|pair| pair[0].0 == pair[1].0
                && pair[0].0.contains(*point)
                && pair[0].1.a == 1.
                && pair[1].1.a < 1.));
    }
    assert!(wire::press(&mut state, &scene, canvas, buttons[1].0));
    assert_eq!(label(&state, buttons[1].0), Some("flow.dashed"));
    assert!(wire::press(&mut state, &scene, canvas, buttons[2].0));
    assert_eq!(label(&state, buttons[2].0), Some("flow.arrow"));
    state.editor_ui.touch = true;
    assert_eq!(label(&state, buttons[2].0), None);
}

#[test]
fn label_zoom_changes_paint_and_hit_area_together() {
    let (mut state, scene, canvas) = editable();
    state
        .edit_annotation(
            &NodeId::new("n2"),
            &NodeId::new("detail"),
            None,
            op_editor_core::prototype::FlowStyle {
                dashed: false,
                arrow: true,
            },
        )
        .unwrap();
    state.clear_selection();
    state.viewport.zoom = 2.;
    let factor = Point2D::new(2., 2.);
    let fixed = paint(&state, &scene, None);
    assert!(!state.editor_ui.scale_flow_labels);
    state.editor_ui.scale_flow_labels = true;
    let scaled = paint(&state, &scene, None);
    let (_, center) = scaled
        .scales
        .iter()
        .find(|entry| entry.0 == factor && !fixed.scales.contains(entry))
        .unwrap();
    let edge = Point2D::new(center.x, center.y + 20.);
    state.editor_ui.scale_flow_labels = false;
    wire::press_at(&mut state, &scene, canvas, edge, 100);
    assert!(!state.editor_ui.prototype.moving_label());
    state.editor_ui.scale_flow_labels = true;
    assert!(wire::press_at(&mut state, &scene, canvas, edge, 800));
    assert!(state.editor_ui.prototype.moving_label());
}

#[test]
fn drag_free_snap_back_and_double_click_a_label() {
    let (mut state, scene, canvas) = editable();
    let source = NodeId::new("n2");
    let target = NodeId::new("detail");
    let id = state
        .edit_annotation(
            &source,
            &target,
            None,
            op_editor_core::prototype::FlowStyle {
                dashed: false,
                arrow: true,
            },
        )
        .unwrap();
    state.clear_selection();
    let center = Point2D::new(320., 100.);
    let detached = Point2D::new(300., 159.);
    let drag = |state: &mut EditorState, from: Point2D, to: Point2D, time| {
        assert!(wire::press_at(state, &scene, canvas, from, time));
        assert!(state.editor_ui.prototype.moving_label());
        assert!(wire::move_drag(state, to.x, to.y));
        assert!(wire::release(state, &scene));
        assert!(!state.editor_ui.prototype.moving_label());
        connections(state.active_children())[0].routing.clone()
    };
    let free = drag(&mut state, center, detached, 100);
    assert!(free.label_offset.is_some());
    assert!(free.label_position.is_none());
    let on_line = drag(&mut state, detached, Point2D::new(251., 110.), 200);
    assert!(on_line.label_offset.is_none());
    assert!((0.18..0.32).contains(&on_line.label_position.unwrap()));
    assert!(state.undo());
    assert_eq!(connections(state.active_children())[0].routing, free);
    let reset = drag(&mut state, detached, Point2D::new(320., 106.), 800);
    assert!(reset.automatic());
    assert!(wire::press_at(&mut state, &scene, canvas, center, 850));
    assert!(wire::release(&mut state, &scene));
    assert!(state.ui.layer_rename.is_none());
    assert!(wire::press_at(&mut state, &scene, canvas, center, 990));
    assert!(state.editor_ui.prototype.drag.is_none());
    assert!(state.rename_append("统计时长"));
    assert!(state.rename_commit());
    assert!(
        matches!(&connections(state.active_children())[0].kind, LinkKind::Annotation { id: key, label, .. } if key == &id && label == "统计时长")
    );
}

#[test]
fn selected_waypoint_consumes_delete_without_removing_the_jump() {
    let (mut state, scene, canvas) = editable();
    assert!(state.edit_jump(&NodeId::new("n2"), None, Some(&NodeId::new("detail"))));
    state.clear_selection();
    let mut link = connections(state.active_children()).remove(0);
    state.editor_ui.prototype.selected = Some(link.clone());
    let hint = |state: &EditorState, point| {
        wire::tooltip::hit(state, &scene, canvas, point).map(|(_, key)| key)
    };
    assert_eq!(
        hint(&state, Point2D::new(320., 120.)),
        Some("flow.addWaypoint")
    );
    let mut route = link.routing.clone();
    route.via = vec![[230., 60.], [370., 85.]];
    assert!(state.adjust_connection(&link, route.clone()));
    link.routing = route;
    state.editor_ui.prototype.selected = Some(link.clone());
    let point = Point2D::new(240., 80.);
    assert_eq!(hint(&state, point), Some("flow.moveWaypoint"));
    assert!(wire::press_at(&mut state, &scene, canvas, point, 100));
    wire::release(&mut state, &scene);
    assert_eq!(state.editor_ui.prototype.selected_waypoint, Some(0));
    let delete = op_editor_core::host_keyboard_transitions::delete_selection_with_history;
    assert!(delete(&mut state));
    assert!(state.editor_ui.prototype.selected_waypoint.is_none());
    delete(&mut state);
    assert_eq!(
        connections(state.active_children())[0].routing.via,
        [[370., 85.]]
    );
    assert!(state.undo());
    assert_eq!(connections(state.active_children()), [link]);
}

#[test]
fn toolbar_reset_preserves_jump_and_trash_follows_waypoint_selection() {
    let (mut state, scene, canvas) = editable();
    assert!(state.edit_jump(&NodeId::new("n2"), None, Some(&NodeId::new("detail"))));
    let original = connections(state.active_children()).remove(0);
    let mut route = original.routing.clone();
    route.via = vec![[240., 100.], [360., 100.]];
    assert!(state.adjust_connection(&original, route));
    state.clear_selection();
    let link = connections(state.active_children()).remove(0);
    state.editor_ui.prototype.selected = Some(link.clone());
    let hint = |state: &EditorState, point| {
        wire::tooltip::hit(state, &scene, canvas, point).map(|(_, key)| key)
    };
    let trash = Point2D::new(334., 88.);
    let reset = Point2D::new(306., 88.);
    assert_eq!(hint(&state, trash), Some("flow.deleteJump"));
    assert!(wire::press_at(
        &mut state,
        &scene,
        canvas,
        Point2D::new(250., 120.),
        100
    ));
    wire::release(&mut state, &scene);
    assert_eq!(hint(&state, trash), Some("flow.deleteWaypoint"));
    assert_eq!(hint(&state, reset), Some("flow.resetCurve"));
    assert!(wire::press(&mut state, &scene, canvas, reset));
    assert_eq!(connections(state.active_children()), [original]);
    assert_eq!(
        hint(&state, Point2D::new(320., 88.)),
        Some("flow.deleteJump")
    );
    assert!(state.undo());
    assert_eq!(connections(state.active_children()), [link]);
}

#[test]
fn double_click_removes_only_the_clicked_waypoint_and_can_be_undone() {
    let (mut state, scene, canvas) = editable();
    assert!(state.edit_jump(&NodeId::new("n2"), None, Some(&NodeId::new("detail"))));
    let mut link = connections(state.active_children()).remove(0);
    let mut route = link.routing.clone();
    route.via = vec![[230., 60.], [370., 85.]];
    assert!(state.adjust_connection(&link, route.clone()));
    link.routing = route;
    state.clear_selection();
    state.editor_ui.prototype.selected = Some(link.clone());
    let click = |state: &mut EditorState, time| {
        assert!(wire::press_at(
            state,
            &scene,
            canvas,
            Point2D::new(240., 80.),
            time
        ));
        wire::release(state, &scene);
    };
    click(&mut state, 100);
    click(&mut state, 700);
    assert_eq!(connections(state.active_children()), [link.clone()]);
    click(&mut state, 820);
    assert_eq!(
        connections(state.active_children())[0].routing.via,
        [[370., 85.]]
    );
    assert!(state.undo());
    assert_eq!(connections(state.active_children()), [link]);
}

#[test]
fn drag_create_retarget_delete_and_undo_preserve_other_handlers() {
    let (mut state, scene, canvas) = editable();
    let saved = state.doc.clone();
    assert!(wire::press(
        &mut state,
        &scene,
        canvas,
        Point2D::new(210., 107.)
    ));
    assert!(wire::move_drag(&mut state, 500., 100.));
    assert!(wire::release(&mut state, &scene));
    let first = state.doc.clone();
    assert_eq!(
        connections(state.active_children())[0].target.as_str(),
        "detail"
    );
    assert!(wire::press(
        &mut state,
        &scene,
        canvas,
        Point2D::new(450., 120.)
    ));
    assert!(wire::move_drag(&mut state, 490., 370.));
    assert!(wire::release(&mut state, &scene));
    let second = state.doc.clone();
    assert_eq!(
        connections(state.active_children())[0].target.as_str(),
        "end"
    );
    assert!(wire::press(
        &mut state,
        &scene,
        canvas,
        Point2D::new(300., 270.)
    ));
    assert!(op_editor_core::host_keyboard_transitions::delete_selection_with_history(&mut state));
    assert_eq!(state.doc, saved);
    for expected in [second, first, saved] {
        assert!(state.undo());
        assert_eq!(state.doc, expected);
    }
}

#[test]
fn note_survives_roundtrip_and_has_no_jump_or_dangling_end_after_delete() {
    let (mut state, scene, canvas) = editable();
    let original = state.doc.clone();
    assert!(wire::press(
        &mut state,
        &scene,
        canvas,
        Point2D::new(210., 133.)
    ));
    wire::move_drag(&mut state, 490., 110.);
    wire::release(&mut state, &scene);
    assert!(state.rename_append("打开弹窗"));
    assert!(state.rename_commit());
    let saved = serde_json::to_string(&state.doc).unwrap();
    let mut reopened = EditorState::from_document(jian_ops_schema::load_str(&saved).unwrap().value);
    let links = connections(reopened.active_children());
    assert_eq!(links.len(), 1);
    assert!(matches!(&links[0].kind, LinkKind::Annotation {label,..} if label=="打开弹窗"));
    let baseline = jian_ops_schema::load_str(&serde_json::to_string(&original).unwrap())
        .unwrap()
        .value;
    assert_eq!(reopened.doc.children[0], baseline.children[0]);
    reopened.set_single_selection(NodeId::new("detail"));
    assert!(
        op_editor_core::host_keyboard_transitions::delete_selection_with_history(&mut reopened)
    );
    assert!(connections(reopened.active_children()).is_empty());
    assert!(reopened.undo());
    assert_eq!(connections(reopened.active_children()), links);
}

#[test]
fn cancelled_empty_and_ambiguous_drops_leave_the_document_untouched() {
    let (mut state, scene, canvas) = editable();
    let previous = state.doc.clone();
    for cancel in [true, false] {
        assert!(wire::press(
            &mut state,
            &scene,
            canvas,
            Point2D::new(210., 107.)
        ));
        wire::move_drag(&mut state, 800., 100.);
        if cancel {
            assert!(wire::cancel(&mut state));
        }
        assert_eq!(wire::release(&mut state, &scene), !cancel);
        assert_eq!(state.doc, previous);
        assert!(!state.undo());
    }
    let (mut state, _) = prototype();
    let ambiguous = connections(state.active_children());
    assert!(!ambiguous[0].editable());
    assert!(!state.edit_jump(&ambiguous[0].source, Some(&ambiguous[0]), None));
    assert!(!state.undo());
}

#[test]
fn changing_a_replace_route_preserves_its_options() {
    let (mut state, _, _) = editable();
    state.doc.children[0]=serde_json::from_value(serde_json::json!({"type":"frame","id":"n1","screen":"/home","events":{"onLongPress":[{"replace":{"path":"'/detail'","transition":{"kind":"fade","duration":300}}}]}})).unwrap();
    let links = connections(state.active_children());
    assert!(state.edit_jump(&links[0].source, Some(&links[0]), Some(&NodeId::new("end"))));
    let root = serde_json::to_value(&state.doc.children[0]).unwrap();
    assert_eq!(
        root["events"]["onLongPress"][0]["replace"],
        serde_json::json!({"path":"\"/end\"","transition":{"kind":"fade","duration":300}})
    );
}

fn paint(
    state: &EditorState,
    scene: &LayoutScene,
    drag: Option<CanvasNodeDragOverlay>,
) -> RecordingBackend {
    let mut backend = RecordingBackend::default();
    paint_editor_canvas(
        state,
        scene,
        None,
        0,
        drag.is_some(),
        drag,
        &mut backend,
        Rect::xywh(10.0, 20.0, 900.0, 600.0),
    );
    backend
}

fn count_link(backend: &RecordingBackend, start: f32, end: f32, height: f32) -> usize {
    backend
        .stroke_lines
        .iter()
        .filter(|(from, to, _)| {
            *from == Point2D::new(start, height) && *to == Point2D::new(end, height)
        })
        .count()
}

#[test]
fn toggle_is_local_and_preview_never_shows_connections() {
    let (mut state, scene) = prototype();
    let before = state.doc.clone();
    let revision = state.document_revision();
    let links = |state: &EditorState| count_link(&paint(state, &scene, None), 190.0, 450.0, 120.0);
    assert_eq!(links(&state), 0);
    toggle(&mut state);
    assert_eq!(links(&state), 1);
    state.editor_ui.preview.mode = true;
    assert_eq!(links(&state), 0);
    state.editor_ui.preview.mode = false;
    toggle(&mut state);
    assert_eq!(links(&state), 0);
    assert_eq!(state.doc, before);
    assert_eq!(state.document_revision(), revision);
}

#[test]
fn tracks_source_ancestors_and_target_drag_at_canvas_zoom() {
    let (mut state, mut scene) = prototype();
    toggle(&mut state);
    state.viewport.zoom = 0.5;
    state.viewport.pan_x = 30.0;
    state.viewport.pan_y = 10.0;
    let drag = |id: &str, left, top| {
        Some(CanvasNodeDragOverlay {
            node_id: id.into(),
            target_origin_doc: Point2D::new(left, top),
        })
    };
    let moving = paint(&state, &scene, drag("n1", 80.0, 40.0));
    assert_eq!(count_link(&moving, 150.0, 260.0, 80.0), 1);
    let moving = paint(&state, &scene, drag("detail", 500.0, 0.0));
    assert_eq!(count_link(&moving, 130.0, 290.0, 80.0), 1);
    scene.pages[0].children[1].bounds.origin.x = 500.0;
    let settled = paint(&state, &scene, None);
    assert_eq!(count_link(&settled, 130.0, 290.0, 80.0), 1);
}

#[test]
fn hidden_removed_or_ambiguous_destinations_leave_no_stale_links() {
    let (mut state, mut scene) = prototype();
    toggle(&mut state);
    let links = |state: &EditorState, scene: &LayoutScene| {
        count_link(&paint(state, scene, None), 190.0, 450.0, 120.0)
    };
    scene.pages[0].children[0].hidden = true;
    assert_eq!(links(&state, &scene), 0);
    scene.pages[0].children[0].hidden = false;
    assert_eq!(links(&state, &scene), 1);
    scene.pages[0].children[1].hidden = true;
    assert_eq!(links(&state, &scene), 0);
    scene.pages[0].children[1].hidden = false;
    state
        .doc
        .children
        .push(serde_json::from_str(r#"{"type":"frame","id":"other","screen":"/detail"}"#).unwrap());
    assert_eq!(links(&state, &scene), 0);
    state.doc.children.pop();
    assert_eq!(links(&state, &scene), 1);
    state.doc.children.pop();
    assert_eq!(links(&state, &scene), 0);
}

#[test]
fn replace_tracks_vertical_layout_and_dynamic_actions_do_not_guess_targets() {
    let (mut state, mut scene) = prototype();
    toggle(&mut state);
    state.doc.children[0] = serde_json::from_value(serde_json::json!({
        "type":"frame", "id":"n1", "screen":"/home", "children":[
            {"type":"rectangle", "id":"n2", "events":{
                "onLongPress":[{"replace":{"path":"'/detail'"}}]
            }}
        ]
    }))
    .unwrap();
    scene.pages[0].children[1].bounds.origin = Point2D::new(20.0, 300.0);
    let has_link = |state: &EditorState| {
        paint(state, &scene, None)
            .stroke_lines
            .iter()
            .any(|(from, to, _)| {
                *from == Point2D::new(130.0, 140.0) && *to == Point2D::new(130.0, 320.0)
            })
    };
    assert!(has_link(&state));
    state.doc.children[0] = serde_json::from_value(serde_json::json!({
        "type":"frame", "id":"n1", "screen":"/home", "children":[
            {"type":"rectangle", "id":"n2", "events":{
                "onTap":[{"pop":null}, {"push":"$app.destination"}, {"push":"'/missing'"}]
            }}
        ]
    }))
    .unwrap();
    assert!(!has_link(&state));
}
