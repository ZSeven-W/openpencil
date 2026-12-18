use super::*;
use jian_core::layout::measure::EstimateBackend;
use std::rc::Rc;

fn session(presenting: bool) -> PreviewSession {
    let doc = jian_ops_schema::load_str(r#"{
        "version":"1.1","formatVersion":"1.1","id":"hotspots",
        "app":{"id":"test","name":"Preview","version":"1"},
        "children":[{"id":"board","type":"frame","width":400,"height":300,"layout":"none","children":[
          {"type":"frame","id":"button","x":16,"y":16,"width":140,"height":40,"cornerRadius":8,
           "events":{"onTap":[{"toast":"'ok'"}]},"layout":"none","children":[
              {"type":"text","id":"label","content":"OK","x":8,"y":8,"width":48,"height":20}]},
          {"type":"rectangle","id":"disabled","x":16,"y":80,"width":80,"height":32,
           "events":{"onTap":[{"toast":"'no'"}]},"gestures":{"disabledEvents":["onTap"]}},
          {"type":"switch","id":"toggle","x":16,"y":120,"width":44,"height":24},
          {"type":"rectangle","id":"double","x":16,"y":180,"width":80,"height":32,
           "events":{"onDoubleTap":[{"toast":"'double'"}]}}
        ]}]
    }"#).unwrap().value;
    PreviewSession::enter(
        &doc,
        (400.0, 300.0),
        &Default::default(),
        0,
        true,
        presenting,
        Rc::new(EstimateBackend),
        0,
    )
    .unwrap()
}

fn click(session: &mut PreviewSession, point: (f32, f32), time: u64) {
    session.dispatch_pointer_phase_at(point.0, point.1, PointerPhase::Down, time);
    session.dispatch_pointer_phase_at(point.0, point.1, PointerPhase::Up, time + 20);
}

#[test]
fn hover_follows_tap_owner_and_ignores_disabled_controls() {
    let mut session = session(false);
    for (point, expected) in [
        ((30., 32.), true),
        ((140., 32.), true),
        ((30., 95.), false),
        ((30., 130.), true),
        ((300., 200.), false),
    ] {
        session.dispatch_pointer_phase_at(point.0, point.1, PointerPhase::Hover, 100);
        assert_eq!(session.hovering_hotspot(), expected, "{point:?}");
    }
}

#[test]
fn double_click_flashes_only_in_paint_and_expires_without_further_input() {
    let mut session = session(false);
    click(&mut session, (300., 200.), 10);
    assert!(session.hotspots.started.is_none());
    click(&mut session, (302., 201.), 160);
    assert_eq!(session.hotspots.next_frame(180), Some(196));
    assert!(session.pump(240).needs_redraw);
    assert_eq!(session.hotspots.alpha(240), 0.5);
    let painted = session.scene_for_paint(2.0);
    let page = painted.active_page().unwrap();
    let mark = page.find("button:hotspot").unwrap();
    assert_eq!(mark.bounds, page.find("button").unwrap().bounds);
    assert_eq!(mark.corner_radius, 8.0);
    assert_eq!(mark.stroke.as_ref().unwrap().width, 0.75);
    for (suffix, width) in [("ring", 1.5), ("halo", 3.5)] {
        let layer = page.find(&format!("button:hotspot:{suffix}")).unwrap();
        assert_eq!(layer.bounds, mark.bounds);
        assert_eq!(layer.corner_radius, mark.corner_radius);
        let stroke = layer.stroke.as_ref().unwrap();
        assert_eq!(stroke.width, width);
        assert_eq!(stroke.align, SceneStrokeAlign::Outside);
    }
    assert!(page.find("toggle:hotspot").is_some());
    assert!(page.find("disabled:hotspot").is_none());
    assert!(page.find("label:hotspot").is_none());
    assert!(session
        .scene
        .active_page()
        .unwrap()
        .find("button:hotspot")
        .is_none());
    assert_eq!(session.hotspots.alpha(500), 1.0);
    assert_eq!(session.hotspots.alpha(1250), 0.5);
    assert!(session.pump(1400).needs_redraw);
    assert!(session.hotspots.next_frame(1400).is_none());
}

#[test]
fn desktop_margins_reveal_hotspots_without_dispatching_to_content() {
    use crate::device_frame::{compute_frame_geometry, device_surface_at};
    use op_editor_core::PreviewDeviceKind;
    use op_editor_ui::Rect;
    let frame = compute_frame_geometry(
        PreviewDeviceKind::Desktop,
        Rect::xywh(0., 0., 1440., 900.),
        Rect::xywh(0., 0., 1120., 824.),
        None,
        None,
    );
    for horizontal in [80., 1360.] {
        let mut preview = session(false);
        let point = Point2D::new(horizontal, 400.);
        assert!(device_surface_at(&frame, point, 0.).is_none());
        preview.press_frame_margin(&frame, point, 10);
        assert!(!preview.release_frame_margin(20));
        preview.press_frame_margin(&frame, point, 100);
        assert!(preview.release_frame_margin(120));
        assert!(preview.pump(260).needs_redraw);
        assert!(preview
            .scene_for_paint(1.)
            .active_page()
            .unwrap()
            .find("button:hotspot:ring")
            .is_some());
        assert!(preview.interaction().hovered_node().is_none());
    }
    for (horizontal, drag, presenting) in [
        (1450., false, false),
        (1360., true, false),
        (80., false, true),
    ] {
        let mut preview = session(presenting);
        for time in [10, 120] {
            let point = Point2D::new(horizontal, 400.);
            preview.press_frame_margin(&frame, point, time);
            if drag {
                preview.move_frame_margin(Point2D::new(1100., 400.));
                preview.move_frame_margin(point);
            }
            assert!(!preview.release_frame_margin(time + 20));
        }
        assert!(preview.hotspots.started.is_none());
    }
}

#[test]
fn actions_and_drags_do_not_trigger_hints() {
    let mut session = session(false);
    for point in [(30., 32.), (32., 190.)] {
        click(&mut session, point, 10);
        click(&mut session, point, 110);
        assert!(session.hotspots.started.is_none());
    }
    click(&mut session, (300., 200.), 300);
    session.dispatch_pointer_phase_at(300., 200., PointerPhase::Down, 420);
    session.dispatch_pointer_phase_at(200., 200., PointerPhase::Move, 430);
    session.dispatch_pointer_phase_at(300., 200., PointerPhase::Up, 450);
    assert!(session.hotspots.started.is_none());
}

#[test]
fn slideshow_never_displays_prototype_hints() {
    let mut session = session(true);
    session.dispatch_pointer_phase_at(30., 32., PointerPhase::Hover, 5);
    assert!(!session.hovering_hotspot());
    click(&mut session, (300., 200.), 10);
    click(&mut session, (300., 200.), 110);
    assert!(session.hotspots.started.is_none());
}
