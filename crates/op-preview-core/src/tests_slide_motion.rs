use super::PreviewSession;

fn opacity(session: &PreviewSession, id: &str) -> f32 {
    session
        .overlay_runtime_state(&session.scene)
        .active_page()
        .unwrap()
        .find(id)
        .unwrap()
        .effective_opacity()
}

#[test]
fn slideshow_motion_is_scoped_and_restarts_only_on_board_changes() {
    let board = |id: &str| {
        serde_json::json!({
            "type":"frame","id":id,"width":200,"height":200,
            "children":[{"type":"rectangle","id":format!("{id}-title"),"width":100,"height":100,
                "animations":[{"trigger":"mount","durationMs":1000,"easing":"linear","keyframes":[
                    {"offset":0,"values":{"opacity":0}}, {"offset":1,"values":{"opacity":1}}
                ]}]}]
        })
    };
    let source = serde_json::json!({"version":"1.1","formatVersion":"1.1", "children":[board("first"),board("second")]});
    let doc = jian_ops_schema::load_str(&source.to_string())
        .unwrap()
        .value;
    let mut session = PreviewSession::enter(
        &doc,
        (400., 400.),
        &Default::default(),
        0,
        false,
        true,
        op_pen_loader::layout_measure_backend(),
        0,
    )
    .unwrap();
    session.show_slide("second", 0);
    assert_eq!(session.active_animation_track_count(), 1);
    assert!(session.root_scene_rect("first").is_some());
    session.pump(5000);
    session.show_slide("first", 5000);
    assert!(opacity(&session, "first-title") < 0.001);
    session.pump(5500);
    session.show_slide("first", 5500);
    assert!((opacity(&session, "first-title") - 0.5).abs() < 0.001);
    session.pump(6000);
    assert!(opacity(&session, "first-title") > 0.999);
    session.show_slide("second", 6000);
    assert!(opacity(&session, "second-title") < 0.001);
    assert_eq!(session.scene.active_page().unwrap().children.len(), 1);
}
