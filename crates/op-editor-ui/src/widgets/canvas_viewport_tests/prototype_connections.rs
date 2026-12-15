use super::*;
use crate::widgets::canvas_paint_scene::paint_editor_canvas;
use crate::widgets::property_panel_dispatch::{apply_property_action, PropertyActionContext};
use crate::widgets::PropertyPanelAction;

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
