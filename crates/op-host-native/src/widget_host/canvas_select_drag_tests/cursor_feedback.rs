use super::*;

fn hint(host: &WidgetHostNative, doc_x: f32, doc_y: f32) -> CursorHint {
    let (left, top) = screen_at(host, doc_x, doc_y);
    host.cursor_hint(left, top, VIEWPORT_W, VIEWPORT_H)
}

#[test]
fn temporary_pan_overrides_frame_label_until_space_is_released() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, FOUR_LEVEL);
    let _ = host.layout_scene();
    host.set_space_pan(true);
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Grab);
    press_doc(&mut host, 424.0, 48.0);
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Grabbing);
    release(&mut host);
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Grab);
    host.set_space_pan(false);
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Move);
}

#[test]
fn move_cursor_is_specific_to_frame_label_drags() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, FOUR_LEVEL);
    let _ = host.layout_scene();
    assert_eq!(hint(&host, 470.0, 130.0), CursorHint::Default);
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Move);
    press_doc(&mut host, 424.0, 48.0);
    assert_eq!(hint(&host, 470.0, 130.0), CursorHint::Move);
    release(&mut host);
    assert_eq!(hint(&host, 470.0, 130.0), CursorHint::Default);
    press_doc(&mut host, 470.0, 130.0);
    assert_eq!(hint(&host, 470.0, 130.0), CursorHint::Default);
}

#[test]
fn locked_frames_and_modals_keep_default_cursor() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, FOUR_LEVEL);
    host.editor_state_mut().active_children_mut()[0]
        .base_mut()
        .locked = Some(true);
    let _ = host.layout_scene();
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Default);
    host.set_space_pan(true);
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Grab);
    host.editor_state_mut().editor_ui.agent_settings_open = true;
    assert_eq!(hint(&host, 424.0, 48.0), CursorHint::Default);
}
