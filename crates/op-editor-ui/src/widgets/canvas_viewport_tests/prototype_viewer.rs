use super::*;
use op_collab::{
    canonical_document_hash, AdmissionGrant, CollabMessage, CommitSeq, ConnectionKey,
    ConnectionPrincipal, Epoch, FrameEnvelope, GuestEffect, GuestSessionCore, OwnerSessionCore,
    ParticipantId, PeerId, PeerNamespace, Role, SessionId, VerifiedAuthMetadata,
};
use op_editor_core::{
    prototype::FlowStyle, AuthenticatedCollabSession, CollabConnectionPhase, CollabUiRole,
};

const NOTE: FlowStyle = FlowStyle {
    dashed: true,
    arrow: true,
};

fn grant(name: &str, role: Role) -> AdmissionGrant {
    AdmissionGrant::new(
        ConnectionPrincipal::from_verified(
            VerifiedAuthMetadata {
                issuer: "test".into(),
                subject: name.into(),
                device_id: name.into(),
                proof_binding: name.into(),
                expires_at_unix_ms: 1_000_000,
                display_name: None,
                avatar_url: None,
            },
            ParticipantId::from(name),
            PeerId::from(name),
            role,
        ),
        PeerNamespace::try_from(name).unwrap(),
    )
}

fn activate(state: &mut EditorState, role: CollabUiRole) {
    assert!(state.editor_ui.collab.set_authenticated_session(
        CollabConnectionPhase::Active,
        AuthenticatedCollabSession {
            session_name: "flow".into(),
            role,
            share_endpoint: None
        },
        Vec::new(),
    ));
}

fn endpoints() -> (EditorState, EditorState, LayoutScene, Rect) {
    let (mut owner, scene, canvas) = editable();
    let source = NodeId::new("n2");
    assert!(owner.edit_jump(&source, None, Some(&NodeId::new("detail"))));
    let note = owner
        .edit_annotation(&source, &NodeId::new("end"), None, NOTE)
        .unwrap();
    assert!(owner.start_rename_layer(note));
    owner.ui.layer_rename.as_mut().unwrap().input.select_all();
    assert!(owner.rename_append("统计时长"));
    assert!(owner.rename_commit());
    owner.clear_selection();
    activate(&mut owner, CollabUiRole::Owner);
    let session = SessionId::from("flow");
    let mut server = OwnerSessionCore::new(
        session.clone(),
        Epoch(1),
        CommitSeq(0),
        ConnectionKey::new(1).unwrap(),
        grant("owner", Role::Owner),
        &owner.doc,
        Default::default(),
    )
    .unwrap();
    let peer = server
        .activate_peer(
            ConnectionKey::new(2).unwrap(),
            grant("reader", Role::Viewer),
            &owner.doc,
        )
        .unwrap();
    assert_eq!(peer.welcome.role, Role::Viewer);
    let mut guest =
        GuestSessionCore::new(session.clone(), Epoch(1), peer.welcome, Default::default()).unwrap();
    let frame = FrameEnvelope::new(
        session,
        Epoch(1),
        CollabMessage::Snapshot(Box::new(peer.snapshot.unwrap())),
    );
    let received = FrameEnvelope::from_json_slice(&frame.to_json_vec().unwrap()).unwrap();
    let mut install = guest
        .accept_frame(received)
        .unwrap()
        .into_iter()
        .find_map(|effect| match effect {
            GuestEffect::PrepareInstall(install) => Some(install),
            _ => None,
        })
        .unwrap();
    let mut viewer = EditorState::from_document(install.take_candidate_document().unwrap());
    let hash = canonical_document_hash(&viewer.doc).unwrap();
    assert_eq!(hash, canonical_document_hash(&owner.doc).unwrap());
    guest.finalize_install(*install, hash).unwrap();
    assert!(!guest.document_mutation_allowed());
    activate(&mut viewer, CollabUiRole::Viewer);
    (owner, viewer, scene, canvas)
}

#[test]
fn filtered_links_leave_no_labels_handles_or_hit_targets() {
    use op_editor_core::prototype::ConnectionVisibility;
    let (mut state, mut viewer, scene, canvas) = endpoints();
    for jumps in [true, false] {
        let filter = ConnectionVisibility {
            jumps,
            notes: !jumps,
        };
        for endpoint in [&mut state, &mut viewer] {
            endpoint.editor_ui.set_connection_visibility(filter);
            let rendered = paint(endpoint, &scene, None);
            assert_eq!(count_link(&rendered, 190., 450., 120.), usize::from(jumps));
            assert_eq!(
                rendered.texts.iter().any(|value| value == "统计时长"),
                !jumps
            );
        }
        state.set_single_selection(NodeId::new("n2"));
        let hidden = Point2D::new(210., if jumps { 133. } else { 107. });
        assert!(!wire::press(&mut state, &scene, canvas, hidden));
        assert!(wire::tooltip::hit(&state, &scene, canvas, hidden).is_none());
        state.clear_selection();
        if !jumps {
            assert!(!wire::press(
                &mut state,
                &scene,
                canvas,
                Point2D::new(300., 120.)
            ));
        }
    }
}

#[test]
fn viewer_receives_both_links_and_toggles_them_locally() {
    let (owner, mut viewer, scene, _) = endpoints();
    let before = viewer.doc.clone();
    let revision = viewer.document_revision();
    let check = |state: &EditorState, visible: bool| {
        let drawn = paint(state, &scene, None);
        assert_eq!(count_link(&drawn, 190., 450., 120.), usize::from(visible));
        assert_eq!(drawn.texts.iter().any(|text| text == "统计时长"), visible);
        assert_eq!(
            drawn
                .stroke_lines
                .iter()
                .any(|(_, _, color)| color.r > 0.9 && color.g < 0.8 && color.b < 0.3),
            visible
        );
    };
    check(&owner, true);
    check(&viewer, true);
    toggle(&mut viewer);
    check(&viewer, false);
    check(&owner, true);
    toggle(&mut viewer);
    check(&viewer, true);
    assert_eq!(viewer.doc, before);
    assert_eq!(viewer.document_revision(), revision);
}

#[test]
fn viewer_toggle_is_independent_of_editing_roles_and_read_only_transitions() {
    let (mut state, _, _, _) = endpoints();
    assert!(state.editor_ui.can_edit_prototype_connections());
    activate(&mut state, CollabUiRole::Viewer);
    assert!(!state.editor_ui.can_edit_prototype_connections());
    toggle(&mut state);
    assert!(!state.editor_ui.prototype_connections_visible());
    activate(&mut state, CollabUiRole::Editor);
    assert!(state.editor_ui.prototype_connections_visible());
    assert!(state.editor_ui.can_edit_prototype_connections());
    state.editor_ui.collab.phase = CollabConnectionPhase::ReadOnly;
    assert!(!state.editor_ui.can_edit_prototype_connections());
}

#[test]
fn viewer_cannot_create_retarget_restyle_rename_or_delete() {
    let (_, mut viewer, scene, canvas) = endpoints();
    let before = viewer.doc.clone();
    let revision = viewer.document_revision();
    viewer.set_single_selection(NodeId::new("n2"));
    for point in [
        Point2D::new(210., 107.),
        Point2D::new(210., 133.),
        Point2D::new(450., 120.),
        Point2D::new(300., 120.),
    ] {
        assert!(!wire::press(&mut viewer, &scene, canvas, point));
        assert!(viewer.editor_ui.prototype.drag.is_none());
    }
    viewer.clear_selection();
    let links = connections(viewer.active_children());
    assert_eq!(links.len(), 2);
    let end = NodeId::new("end");
    assert!(!viewer.edit_jump(&NodeId::new("n1"), None, Some(&end)));
    assert!(viewer
        .edit_annotation(&NodeId::new("n1"), &end, None, NOTE)
        .is_none());
    for link in links {
        if let LinkKind::Annotation { id, .. } = &link.kind {
            assert!(!viewer.start_rename_layer(id.clone()));
            for style in [
                FlowStyle {
                    dashed: false,
                    ..NOTE
                },
                FlowStyle {
                    arrow: false,
                    ..NOTE
                },
            ] {
                assert!(viewer
                    .edit_annotation(&link.source, &link.target, Some(&link), style)
                    .is_none());
            }
        } else {
            assert!(!viewer.edit_jump(&link.source, Some(&link), Some(&end)));
        }
        viewer.editor_ui.prototype.selected = Some(link);
        viewer.delete_prototype_selection();
        assert_eq!(viewer.doc, before);
    }
    assert_eq!(viewer.document_revision(), revision);
    assert!(!viewer.undo());
}

#[test]
fn becoming_a_viewer_during_a_drag_or_rename_discards_the_edit() {
    let (mut state, scene, canvas) = editable();
    assert!(wire::press(
        &mut state,
        &scene,
        canvas,
        Point2D::new(210., 107.)
    ));
    wire::move_drag(&mut state, 490., 110.);
    let before = state.doc.clone();
    activate(&mut state, CollabUiRole::Viewer);
    wire::release(&mut state, &scene);
    assert_eq!(state.doc, before);
    let (mut state, _, _) = editable();
    let id = state
        .edit_annotation(&NodeId::new("n2"), &NodeId::new("end"), None, NOTE)
        .unwrap();
    assert!(state.start_rename_layer(id));
    assert!(state.rename_append("改名"));
    let before = state.doc.clone();
    activate(&mut state, CollabUiRole::Viewer);
    state.rename_commit();
    assert_eq!(state.doc, before);
}
