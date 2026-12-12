//! Layer planning: blits while the view holds still, strip updates from
//! the previous layer on whole device pixels while it pans.

use super::super::WidgetHostNative;
use op_editor_ui::{Point2D, Rect};

const DPI: f32 = 2.0;

fn canvas() -> Rect {
    Rect {
        origin: Point2D::new(240.0, 48.0),
        size: Point2D::new(1000.5, 700.0),
    }
}

fn host() -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    host.set_now_ms(1_000);
    host
}

#[test]
fn an_unchanged_view_reuses_the_layer() {
    let mut host = host();
    let first = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert!(first.source.is_none());
    let again = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert_eq!(again, first);
    assert_eq!(host.pan_cache_stats(), (1, 0, 1));
    let b = first.bounds;
    assert!(b.origin.x <= canvas().origin.x && b.origin.y <= canvas().origin.y);
    assert!(b.origin.x + b.size.x >= canvas().origin.x + canvas().size.x);
    assert!(b.origin.y + b.size.y >= canvas().origin.y + canvas().size.y);
}

#[test]
fn a_pan_builds_from_the_previous_layer_on_whole_device_pixels() {
    let mut host = host();
    let first = host.plan_pan_layer(canvas(), DPI).expect("layer");
    host.editor_state_mut().viewport.pan(10.3, -4.7);
    let next = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert_ne!(next.key, first.key);
    let (source_key, source_bounds) = next.source.expect("source");
    assert_eq!(source_key, first.key);
    // The previous layer moved with the document.
    assert!((source_bounds.origin.x - (first.bounds.origin.x + 10.3)).abs() < 1e-3);
    assert!((source_bounds.origin.y - (first.bounds.origin.y - 4.7)).abs() < 1e-3);
    for d in [
        (source_bounds.origin.x - next.bounds.origin.x) * DPI,
        (source_bounds.origin.y - next.bounds.origin.y) * DPI,
    ] {
        assert!((d - d.round()).abs() < 1e-3, "{d} is not whole device px");
    }
}

#[test]
fn zoom_gestures_and_rebuilt_scenes_start_over() {
    let mut host = host();
    let first = host.plan_pan_layer(canvas(), DPI).expect("layer");
    host.note_viewport_zoom_gesture();
    assert!(host.plan_pan_layer(canvas(), DPI).is_none());
    host.set_now_ms(10_000);
    let after_zoom = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert!(after_zoom.source.is_none());
    assert_ne!(after_zoom.key, first.key);
    host.drop_pan_cache();
    assert!(host
        .plan_pan_layer(canvas(), DPI)
        .expect("layer")
        .source
        .is_none());
}
