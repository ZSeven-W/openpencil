use super::*;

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
    let mut host = WidgetHostNative::new();

    assert!(!host.preview_slideshow_release_point(90.0, 40.0, 390.0, 844.0));
    assert_eq!(host.slideshow_cursor, None);

    host.slideshow_board_press(20.0, 30.0);
    assert!(host.preview_slideshow_release_point(90.0, 40.0, 390.0, 844.0));
    assert_eq!(host.slideshow_cursor, Some((90.0, 40.0)));
}
