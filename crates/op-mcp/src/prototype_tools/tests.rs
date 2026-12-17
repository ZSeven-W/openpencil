use super::PrototypeTool::*;
use super::*;

fn state() -> EditorState {
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.2","children":[
        {"id":"home","type":"frame","screen":"/","children":[
            {"id":"buy","type":"rectangle","name":"Buy"},
            {"id":"locked","type":"rectangle","locked":true},
            {"id":"chain","type":"rectangle","events":{"onTap":[{"push":"\"/cart\""},{"pop":null}]}}
        ]},
        {"id":"cart","type":"frame","screen":"/cart"},
        {"id":"pay","type":"frame","screen":"/pay"}
    ]}"#,
    )
    .unwrap()
    .value;
    EditorState::from_document(doc)
}

fn call(state: &mut EditorState, tool: PrototypeTool, fields: Value) -> Result<Value, String> {
    let args = fields
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string()),
            )
        })
        .collect();
    let payload = match tool.snapshot(state).call(&args) {
        ToolOutcome::OkJson(text) => text,
        ToolOutcome::OkJsonWithCommand(text, command) => {
            assert!(state.apply(command));
            text
        }
        ToolOutcome::Err(_, message) => return Err(message),
        _ => panic!("unexpected result"),
    };
    Ok(serde_json::from_str(&payload).unwrap())
}

#[test]
fn jump_edits_require_the_expected_target_and_protect_handlers() {
    let mut state = state();
    let pair = json!({"sourceId":"buy","targetId":"cart"});
    call(&mut state, SetJump, pair.clone()).unwrap();
    assert!(call(
        &mut state,
        SetJump,
        json!({"sourceId":"buy","targetId":"pay"})
    )
    .is_err());
    call(
        &mut state,
        SetJump,
        json!({"sourceId":"buy","previousTargetId":"cart","targetId":"pay"}),
    )
    .unwrap();
    let graph = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(graph["connections"][0]["route"], "/pay");
    assert_eq!(graph["connections"][1]["editable"], false);
    assert_eq!(graph["unresolved"][0]["action"], "pop");
    assert!(call(&mut state, RemoveJump, pair).is_err());
    assert!(call(
        &mut state,
        RemoveJump,
        json!({"sourceId":"chain","targetId":"cart"})
    )
    .is_err());
    call(
        &mut state,
        RemoveJump,
        json!({"sourceId":"buy","targetId":"pay"}),
    )
    .unwrap();
    assert_eq!(
        call(&mut state, Get, json!({})).unwrap()["connections"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn annotation_updates_preserve_style_and_never_add_navigation() {
    let mut state = state();
    let created = call(
        &mut state,
        UpsertNote,
        json!({"sourceId":"buy","targetId":"cart","label":"Check stock","arrow":true}),
    )
    .unwrap();
    let id = &created["annotationId"];
    call(
        &mut state,
        UpsertNote,
        json!({"sourceId":"buy","targetId":"pay","annotationId":id,"label":"Review order"}),
    )
    .unwrap();
    let graph = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(graph["annotations"][0]["label"], "Review order");
    assert_eq!(graph["annotations"][0]["arrow"], true);
    assert_eq!(graph["annotations"][0]["targetId"], "pay");
    assert_eq!(graph["connections"].as_array().unwrap().len(), 1);
    assert!(call(&mut state, RemoveNote, json!({"annotationId":"buy"})).is_err());
    call(&mut state, RemoveNote, json!({"annotationId":id})).unwrap();
    assert_eq!(
        call(&mut state, Get, json!({})).unwrap()["annotations"],
        json!([])
    );
}

#[test]
fn invalid_edits_leave_the_document_alone() {
    let mut state = state();
    let before = call(&mut state, Get, json!({})).unwrap();
    for fields in [
        json!({"sourceId":"buy","targetId":"missing"}),
        json!({"sourceId":"locked","targetId":"cart"}),
        json!({"sourceId":"buy","targetId":"home"}),
    ] {
        assert!(call(&mut state, SetJump, fields).is_err());
    }
    assert!(call(
        &mut state,
        UpsertNote,
        json!({"sourceId":"buy","targetId":"missing","label":"Invalid"})
    )
    .is_err());
    assert_eq!(call(&mut state, Get, json!({})).unwrap(), before);
}

#[test]
fn hidden_targets_and_preview_do_not_advertise_editable_connections() {
    let mut state = state();
    let pair = json!({"sourceId":"buy","targetId":"cart"});
    call(&mut state, SetJump, pair.clone()).unwrap();
    state.editor_ui.preview.mode = true;
    let graph = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(graph["connections"][0]["editable"], false);
    assert!(call(&mut state, RemoveJump, pair.clone()).is_err());
    state.editor_ui.preview.mode = false;
    assert!(state.apply(EditorCommand::PatchNodeData {
        node_id: NodeId::new("cart"),
        patch_json: json!({"visible":false}).to_string(),
        page_id: None,
    }));
    let graph = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(graph["issues"][0]["code"], "hidden_target");
    assert_eq!(graph["connections"][0]["editable"], false);
    assert!(call(&mut state, RemoveJump, pair).is_err());
}

#[test]
fn validation_reports_missing_and_ambiguous_destinations_and_broken_notes() {
    let doc=jian_ops_schema::load_str(r#"{"version":"1.2","children":[
        {"id":"start","type":"frame","screen":"/","events":{"onTap":[{"push":"\"/missing\""},{"replace":"\"/shared\""}]}},
        {"id":"first","type":"frame","screen":"/shared"},
        {"id":"second","type":"frame","screen":"/shared"},
        {"id":"note","type":"line","visible":false,"role":"openpencil.flow.v1","explain":"{\"from\":\"start\",\"to\":\"gone\",\"style\":{\"dashed\":true,\"arrow\":false}}"}
    ]}"#).unwrap().value;
    let mut state = EditorState::from_document(doc);
    let report = call(&mut state, Validate, json!({})).unwrap();
    assert_eq!(report["valid"], false);
    for code in [
        "missing_target",
        "ambiguous_target",
        "duplicate_route",
        "invalid_endpoint",
    ] {
        assert!(
            report["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|issue| issue["code"] == code),
            "{report}"
        );
    }
}
