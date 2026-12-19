use super::WidgetHostNative;
use op_editor_core::scene_template_catalog::TemplateScene;
use op_editor_core::{EditorState, LeftPanelTab, NodeId, PreviewDeviceKind};
use op_editor_ui::Rect;

const WIDTH: f32 = 1400.0;
const HEIGHT: f32 = 900.0;

fn click(host: &mut WidgetHostNative, rect: Rect) {
    let center = rect.origin + rect.size * 0.5;
    host.apply_cursor_move(center.x, center.y);
    host.apply_press(center.x, center.y, WIDTH, HEIGHT);
    host.apply_release_with_viewport(WIDTH, HEIGHT);
}

fn board(host: &WidgetHostNative) -> Option<&str> {
    host.editor_state.preview_slideshow()?.current_board()
}

fn canvas_host() -> WidgetHostNative {
    let document = jian_ops_schema::load_str(
        r#"{"version":"1.1","pages":[{"id":"page","name":"Page","children":[
            {"type":"frame","id":"first","screen":"/","x":100,"y":80,"width":390,"height":844,"children":[]},
            {"type":"frame","id":"second","screen":"/next","x":940,"y":510,"width":600,"height":420,"children":[]}
        ]}]}"#,
    ).unwrap().value;
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(document));
    host.last_viewport_w = WIDTH;
    host.last_viewport_h = HEIGHT;
    assert!(host.enter_preview((WIDTH, HEIGHT)));
    host.set_now_ms(5000);
    host.settle_mode_transition();
    host.set_preview_device(PreviewDeviceKind::Canvas, WIDTH, HEIGHT);
    host
}

#[test]
fn canvas_preview_keeps_screen_origin_and_zoom_on_navigation() {
    let mut host = canvas_host();
    host.editor_state.viewport.zoom = 1.25;
    host.editor_state.viewport.pan(110.0, -72.0);
    let origin = |host: &WidgetHostNative| {
        let view = host.editor_state.viewport;
        let root = host
            .preview
            .as_ref()
            .unwrap()
            .current_screen_scene_rect()
            .unwrap();
        (
            root.origin.x * view.zoom + view.pan_x,
            root.origin.y * view.zoom + view.pan_y,
        )
    };
    let anchor = origin(&host);
    for (path, width) in [("/next", 600.0), ("/", 390.0)] {
        host.preview.as_ref().unwrap().navigate_to_screen(path);
        host.set_now_ms(host.now_ms + 1000);
        let mut frame = jian_render::PainterSceneAdapter::new(1400, 900, 1.0);
        host.paint(&mut frame, WIDTH, HEIGHT);
        assert_eq!(
            host.preview
                .as_ref()
                .unwrap()
                .current_screen_scene_rect()
                .unwrap()
                .size
                .x,
            width
        );
        assert_eq!(host.editor_state.viewport.zoom, 1.25);
        assert_eq!(origin(&host), anchor);
    }
}

#[test]
fn canvas_preview_space_drag_and_zoom_are_canvas_only() {
    use crate::CursorHint;
    use op_editor_ui::widgets::host_canvas_geometry::status_bar_rect;
    let mut host = canvas_host();
    let status = |host: &WidgetHostNative| status_bar_rect(&host.editor_state, WIDTH, HEIGHT);
    assert!(status(&host).is_some());
    let before = host.editor_state.viewport;
    assert!(host.can_space_pan());
    host.set_space_pan(true);
    assert_eq!(
        host.cursor_hint(600.0, 400.0, WIDTH, HEIGHT),
        CursorHint::Grab
    );
    host.apply_press(600.0, 400.0, WIDTH, HEIGHT);
    assert!(!host.preview_any_pointer_held_for_test());
    assert_eq!(
        host.cursor_hint(600.0, 400.0, WIDTH, HEIGHT),
        CursorHint::Grabbing
    );
    host.apply_cursor_move(695.0, 358.0);
    host.set_space_pan(false);
    host.apply_release_with_viewport(WIDTH, HEIGHT);
    assert!(!host.is_panning_canvas());
    assert_eq!(host.editor_state.viewport.pan_x, before.pan_x + 95.0);
    assert_eq!(host.editor_state.viewport.pan_y, before.pan_y - 42.0);
    for kind in [PreviewDeviceKind::Desktop, PreviewDeviceKind::Phone] {
        host.set_preview_device(kind, WIDTH, HEIGHT);
        assert!(!host.can_space_pan());
        assert!(status(&host).is_none());
        host.set_space_pan(true);
        host.apply_press(600.0, 400.0, WIDTH, HEIGHT);
        assert!(!host.is_panning_canvas());
        host.apply_release_with_viewport(WIDTH, HEIGHT);
        host.set_space_pan(false);
    }
    host.exit_preview();
    host.set_now_ms(10000);
    host.settle_mode_transition();
    assert!(status(&host).is_some());
}

#[test]
fn preview_entry_buttons_choose_modes_and_restore_editing() {
    for scenario in [None, Some(TemplateScene::Slides)] {
        let document = jian_ops_schema::load_str(
            r#"{"version":"1.0.0","children":[
            {"type":"frame","id":"first","x":0,"width":800,"height":450,"children":[]},
            {"type":"frame","id":"second","x":900,"width":800,"height":450,"children":[]},
            {"type":"frame","id":"last","x":1800,"width":800,"height":450,"children":[]}
        ]}"#,
        )
        .unwrap()
        .value;
        let mut host = WidgetHostNative::new();
        let mut state = EditorState::from_document(document);
        state.editor_ui.scenario = scenario;
        host.install_imported_state(state);
        host.editor_state.editor_ui.slides_panel.tab = LeftPanelTab::Slides;
        host.last_viewport_w = WIDTH;
        host.last_viewport_h = HEIGHT;
        host.editor_state
            .set_single_selection(NodeId::new("second"));
        let row = host
            .slides_panel_frame(WIDTH, HEIGHT)
            .unwrap()
            .layout
            .row_rect(1);
        click(&mut host, row);
        let slides = host.slides_panel_frame(WIDTH, HEIGHT).unwrap();
        assert_eq!(slides.active, Some(1));
        let viewport = host.editor_state.viewport;
        let selection = host.editor_state.selection.clone();
        click(&mut host, slides.layout.actions.present);
        assert_eq!(board(&host), Some("second"));
        assert!(!host.left_rail_visible());
        assert_eq!(host.canvas_region(WIDTH, HEIGHT).2, WIDTH);
        click(&mut host, Rect::xywh(1370.0, 420.0, 20.0, 20.0));
        assert_eq!(board(&host), Some("last"));
        assert!(host.preview_slideshow_to_end(false));
        assert_eq!(board(&host), Some("first"));
        click(&mut host, Rect::xywh(10.0, 420.0, 20.0, 20.0));
        assert_eq!(board(&host), Some("second"));
        assert!(host.apply_escape());
        assert_eq!(host.editor_state.viewport, viewport);
        assert_eq!(host.editor_state.selection, selection);
        assert!(host.left_rail_visible());
        click(&mut host, slides.layout.actions.from_start);
        assert_eq!(board(&host), Some("first"));
        assert!(host.apply_escape());
        click(&mut host, Rect::xywh(WIDTH - 60.0, 10.0, 10.0, 20.0));
        assert!(host.editor_state.editor_ui.preview.mode);
        assert!(board(&host).is_none());
        assert!(!host.left_rail_visible());
        assert!(host.ai_chat_rect(WIDTH, HEIGHT).is_none());
        assert!(host
            .panel_resize_hover(host.editor_state.editor_ui.layer_panel_width, 450.0, WIDTH)
            .is_none());
        assert_eq!(host.editor_state.editor_ui.scenario, scenario);
        host.editor_state.viewport.pan_x += 80.0;
        assert!(host.apply_escape());
        host.set_now_ms(5000);
        host.settle_mode_transition();
        assert!(!host.editor_state.editor_ui.preview.mode);
        assert_eq!(host.editor_state.viewport, viewport);
        assert_eq!(host.editor_state.selection, selection);
    }
}
