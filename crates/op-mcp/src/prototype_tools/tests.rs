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
fn instance_override_is_editable_without_detaching_or_modifying_master() {
    let mut state = state();
    state.doc.children.push(serde_json::from_value(json!({"id":"row","type":"frame","reusable":true,"children":[{"id":"name","type":"rectangle"}]})).unwrap());
    state.doc.children.push(
        serde_json::from_value(json!({
            "id":"instance","type":"ref","ref":"row",
            "descendants":{"name":{"name":"Order","events":{"onTap":[{"push":"\"/cart\""}]}}}
        }))
        .unwrap(),
    );
    let master = state.doc.children[3].clone();
    let graph = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(graph["connections"][1]["sourceId"], "instance__name");
    call(&mut state,SetJump,json!({"sourceId":"instance__name","targetId":"pay","previousTargetId":"cart","routing":{"via":[[45,97]],"targetAnchor":"left"}})).unwrap();
    let graph = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(graph["connections"][1]["route"], "/pay");
    assert_eq!(graph["connections"][1]["routing"]["targetAnchor"], "left");
    call(
        &mut state,
        RemoveJump,
        json!({"sourceId":"instance__name","targetId":"pay"}),
    )
    .unwrap();
    assert_eq!(
        call(&mut state, Get, json!({})).unwrap()["connections"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let instance = serde_json::to_value(&state.doc.children[4]).unwrap();
    assert_eq!(instance["type"], "ref");
    assert_eq!(instance["descendants"]["name"]["name"], "Order");
    assert_eq!(state.doc.children[3], master);
}

#[test]
fn partial_note_edit_preserves_omitted_endpoints_and_style() {
    let mut state = state();
    let note = call(&mut state, UpsertNote, json!({"sourceId":"buy","targetId":"cart","label":"Buy","arrow":true,"routing":{"via":[[200,70]]}})).unwrap();
    let id = &note["annotationId"];
    let edit = json!({"annotationId":id,"label":"Review"});
    assert_eq!(
        call(&mut state, UpsertNote, edit.clone()).unwrap()["changed"],
        true
    );
    assert_eq!(
        call(&mut state, UpsertNote, edit).unwrap()["changed"],
        false
    );
    call(
        &mut state,
        UpsertNote,
        json!({"annotationId":id,"targetId":"pay"}),
    )
    .unwrap();
    let graph = call(&mut state, Get, json!({})).unwrap();
    let updated = &graph["annotations"][0];
    assert_eq!(updated["sourceId"], "buy");
    assert_eq!(updated["targetId"], "pay");
    assert_eq!(updated["label"], "Review");
    assert_eq!(updated["arrow"], true);
    assert_eq!(updated["routing"]["via"], json!([[200.0, 70.0]]));
    for invalid in [
        json!({"sourceId":"buy","label":"New"}),
        json!({"annotationId":id,"sourceId":""}),
        json!({"annotationId":id,"sourceId":"locked"}),
        json!({"annotationId":"missing","label":"No"}),
    ] {
        assert!(call(&mut state, UpsertNote, invalid).is_err());
    }
    assert_eq!(call(&mut state, Get, json!({})).unwrap(), graph);
}

#[test]
fn editing_navigation_and_note_endpoints_preserves_authored_curves() {
    let mut state = state();
    let routing = json!({"via":[[318,52]],"sourceAnchor":"right"});
    call(
        &mut state,
        SetJump,
        json!({"sourceId":"buy","targetId":"cart","action":"replace","routing":routing}),
    )
    .unwrap();
    let snapshot = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(snapshot["connections"][0]["action"], "replace");
    call(
        &mut state,
        SetJump,
        json!({"sourceId":"buy","targetId":"cart","action":"push","previousTargetId":"cart"}),
    )
    .unwrap();
    let note = call(
        &mut state,
        UpsertNote,
        json!({"sourceId":"buy","targetId":"pay","label":"Stock","routing":routing}),
    )
    .unwrap();
    let before = call(&mut state, Get, json!({})).unwrap();
    let change = json!({"sourceId":"cart","targetId":"pay","annotationId":note["annotationId"]});
    call(&mut state, UpsertNote, change.clone()).unwrap();
    assert_eq!(
        call(&mut state, UpsertNote, change).unwrap()["changed"],
        false
    );
    let after = call(&mut state, Get, json!({})).unwrap();
    assert_eq!(after["connections"][0]["action"], "push");
    assert_eq!(
        after["connections"][0]["routing"],
        snapshot["connections"][0]["routing"]
    );
    assert_eq!(after["annotations"][0]["sourceId"], "cart");
    assert_eq!(
        after["annotations"][0]["routing"],
        before["annotations"][0]["routing"]
    );
    assert_eq!(
        after["annotations"][0]["annotationId"],
        note["annotationId"]
    );
    assert!(call(
        &mut state,
        SetJump,
        json!({"sourceId":"buy","targetId":"cart","action":"pop"})
    )
    .unwrap_err()
    .contains("action"));
    assert!(call(&mut state, UpsertNote, json!({"sourceId":"buy","targetId":"pay","routing":{"labelPosition":0.5,"labelOffset":[0,0]}})).unwrap_err().contains("labelPosition"));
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
