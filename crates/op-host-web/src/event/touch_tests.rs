use super::*;

#[test]
fn pointer_kind_parses_w3c_strings() {
    assert_eq!(PointerKind::from_w3c("mouse"), PointerKind::Mouse);
    assert_eq!(PointerKind::from_w3c("touch"), PointerKind::Touch);
    assert_eq!(PointerKind::from_w3c("pen"), PointerKind::Pen);
    assert_eq!(PointerKind::from_w3c(""), PointerKind::Mouse);
    assert!(PointerKind::Touch.prefers_touch_density());
    assert!(!PointerKind::Mouse.prefers_touch_density());
    assert!(!PointerKind::Pen.prefers_touch_density());
}

#[test]
fn single_touch_tap_and_drag_toggles_touch_density() {
    let mut tracker = PointerGestureTracker::new();
    let down = tracker.on_pointer_down(PointerSample::simple(
        1,
        PointerKind::Touch,
        100.0,
        120.0,
        0,
        1_000,
    ));
    assert_eq!(
        down,
        vec![
            TouchAction::SetTouchDensity(true),
            TouchAction::PrimaryPress { x: 100.0, y: 120.0 },
        ]
    );
    let moved = tracker.on_pointer_move(PointerSample::simple(
        1,
        PointerKind::Touch,
        130.0,
        125.0,
        0,
        1_050,
    ));
    assert_eq!(moved, vec![TouchAction::CursorMove { x: 130.0, y: 125.0 }]);
    assert!(
        !tracker.is_long_press_armed(),
        "dragging beyond 8px slop must cancel long-press"
    );
    let up = tracker.on_pointer_up(PointerSample::simple(
        1,
        PointerKind::Touch,
        130.0,
        125.0,
        0,
        1_100,
    ));
    assert_eq!(
        up,
        vec![TouchAction::Release {
            was_middle_pan: false
        }]
    );

    // Switching to mouse clears touch density once.
    let mouse = tracker.on_pointer_down(PointerSample::simple(
        2,
        PointerKind::Mouse,
        50.0,
        60.0,
        0,
        2_000,
    ));
    assert_eq!(
        mouse,
        vec![
            TouchAction::SetTouchDensity(false),
            TouchAction::PrimaryPress { x: 50.0, y: 60.0 },
        ]
    );
}

#[test]
fn long_press_fires_after_450ms_within_slop_and_suppresses_trailing_release() {
    let mut tracker = PointerGestureTracker::new();
    tracker.on_pointer_down(PointerSample::simple(
        1,
        PointerKind::Touch,
        200.0,
        300.0,
        0,
        1_000,
    ));
    // Small jitter within 8px slop keeps long-press armed.
    tracker.on_pointer_move(PointerSample::simple(
        1,
        PointerKind::Touch,
        204.0,
        303.0,
        0,
        1_200,
    ));
    assert!(tracker.is_long_press_armed());
    assert!(tracker.poll_long_press(1_449).is_empty());

    let fired = tracker.poll_long_press(1_450);
    assert_eq!(
        fired,
        vec![
            TouchAction::Release {
                was_middle_pan: false
            },
            TouchAction::ContextPress { x: 204.0, y: 303.0 },
        ]
    );
    // Lifting the finger after the context menu opened does not emit a duplicate release.
    assert!(tracker
        .on_pointer_up(PointerSample::simple(
            1,
            PointerKind::Touch,
            204.0,
            303.0,
            0,
            1_600
        ))
        .is_empty());
}

#[test]
fn two_finger_pinch_and_pan_tracks_midpoint_and_zoom_direction() {
    let mut tracker = PointerGestureTracker::new();
    let first = tracker.on_pointer_down(PointerSample::simple(
        1,
        PointerKind::Touch,
        100.0,
        200.0,
        0,
        100,
    ));
    assert!(first
        .iter()
        .any(|a| matches!(a, TouchAction::PrimaryPress { .. })));

    // Second finger cancels single-finger drag and starts pinch.
    let second = tracker.on_pointer_down(PointerSample::simple(
        2,
        PointerKind::Touch,
        200.0,
        200.0,
        0,
        120,
    ));
    assert_eq!(
        second,
        vec![TouchAction::Release {
            was_middle_pan: false
        }]
    );
    assert!(!tracker.is_long_press_armed());

    // Spread fingers wider (distance 100 -> 150) and shift midpoint +20 in Y.
    let spread = tracker.on_pointer_move(PointerSample::simple(
        2,
        PointerKind::Touch,
        250.0,
        240.0,
        0,
        140,
    ));
    assert_eq!(spread.len(), 1);
    match spread[0] {
        TouchAction::PinchPan {
            midpoint_x,
            midpoint_y,
            pan_dx,
            pan_dy,
            zoom_delta_y,
        } => {
            assert!((midpoint_x - 175.0).abs() < 0.01);
            assert!((midpoint_y - 220.0).abs() < 0.01);
            assert!((pan_dx - 25.0).abs() < 0.01);
            assert!((pan_dy - 20.0).abs() < 0.01);
            assert!(zoom_delta_y > 0.0, "spreading fingers must zoom in");
        }
        other => panic!("expected PinchPan, got {other:?}"),
    }

    // Lifting one finger must not jump into a single-finger drag.
    assert!(tracker
        .on_pointer_up(PointerSample::simple(
            2,
            PointerKind::Touch,
            250.0,
            240.0,
            0,
            160
        ))
        .is_empty());
    assert!(tracker
        .on_pointer_move(PointerSample::simple(
            1,
            PointerKind::Touch,
            110.0,
            210.0,
            0,
            170
        ))
        .is_empty());
    // Lifting the final finger resets cleanly.
    assert!(tracker
        .on_pointer_up(PointerSample::simple(
            1,
            PointerKind::Touch,
            110.0,
            210.0,
            0,
            180
        ))
        .is_empty());
    assert_eq!(tracker.active_touch_count(), 0);
}

#[test]
fn pen_rejects_palm_touches_while_active_and_during_grace_window() {
    let mut tracker = PointerGestureTracker::new();
    // Accidental palm touch starts right before stylus lands.
    tracker.on_pointer_down(PointerSample::simple(
        1,
        PointerKind::Touch,
        300.0,
        400.0,
        0,
        1_000,
    ));
    let pen_down = tracker.on_pointer_down(PointerSample::simple(
        2,
        PointerKind::Pen,
        120.0,
        140.0,
        0,
        1_020,
    ));
    // Stylus cancels palm touch and begins its own press.
    assert_eq!(
        pen_down,
        vec![
            TouchAction::Release {
                was_middle_pan: false
            },
            TouchAction::SetTouchDensity(false),
            TouchAction::PrimaryPress { x: 120.0, y: 140.0 },
        ]
    );
    // Subsequent palm touches while pen is active are dropped.
    assert!(tracker
        .on_pointer_down(PointerSample::simple(
            3,
            PointerKind::Touch,
            310.0,
            410.0,
            0,
            1_050
        ))
        .is_empty());

    // Pen lifts at 1_100; grace period rejects palm through 1_280.
    tracker.on_pointer_up(PointerSample::simple(
        2,
        PointerKind::Pen,
        120.0,
        140.0,
        0,
        1_100,
    ));
    assert!(tracker
        .on_pointer_down(PointerSample::simple(
            4,
            PointerKind::Touch,
            310.0,
            410.0,
            0,
            1_250
        ))
        .is_empty());
    // After grace window expires, touch works again.
    let after_grace = tracker.on_pointer_down(PointerSample::simple(
        5,
        PointerKind::Touch,
        310.0,
        410.0,
        0,
        1_300,
    ));
    assert_eq!(
        after_grace,
        vec![
            TouchAction::SetTouchDensity(true),
            TouchAction::PrimaryPress { x: 310.0, y: 410.0 },
        ]
    );
}

#[test]
fn pointer_cancel_and_blur_reset_release_active_drags() {
    let mut tracker = PointerGestureTracker::new();
    tracker.on_pointer_down(PointerSample::simple(
        7,
        PointerKind::Mouse,
        40.0,
        40.0,
        1,
        500,
    ));
    assert_eq!(
        tracker.on_pointer_cancel(7, 520),
        vec![TouchAction::Release {
            was_middle_pan: true
        }]
    );

    tracker.on_pointer_down(PointerSample::simple(
        8,
        PointerKind::Touch,
        50.0,
        60.0,
        0,
        600,
    ));
    assert_eq!(
        tracker.reset_all(),
        vec![TouchAction::Release {
            was_middle_pan: false
        }]
    );
    assert_eq!(tracker.active_touch_count(), 0);
    assert!(tracker.reset_all().is_empty());
}

#[test]
fn touch_lock_css_disables_browser_gestures_and_callouts() {
    assert!(CANVAS_TOUCH_LOCK_CSS.contains("touch-action: none"));
    assert!(CANVAS_TOUCH_LOCK_CSS.contains("user-select: none"));
    assert!(CANVAS_TOUCH_LOCK_CSS.contains("-webkit-user-select: none"));
    assert!(CANVAS_TOUCH_LOCK_CSS.contains("-webkit-touch-callout: none"));
    assert!(CANVAS_TOUCH_LOCK_CSS.contains("overscroll-behavior: none"));
}
