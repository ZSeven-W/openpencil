//! 7-platform accessibility action dispatch (`A11yActionIntent`) and
//! preference synchronization for `op-engine-ffi`.
//!
//! Bridges incoming assistive-technology intents from iOS VoiceOver
//! (`UIAccessibility`), Android TalkBack (`AccessibilityNodeProvider`),
//! HarmonyOS ScreenReader (`ArkUI_AccessibilityProvider`), and `accesskit`
//! desktop/web clients into deterministic mutations on [`Session`].

use std::collections::HashMap;

use jian_a11y::accesskit::{ActionRequest, NodeId as AccessNodeId};
use jian_a11y::{
    translate_action_request, A11yActionIntent, A11yError, A11yPreferences, LiveAnnounceQueue,
};
use op_editor_core::NodeId;
use op_editor_ui::layout_scene::NodeKind;
use op_editor_ui::Point2D;
use thiserror::Error;

use crate::error::{read_utf8, write_bytes, FfiError, FfiResult, STRING_CAP};
use crate::lifecycle::{call_session, Session};
use crate::OpStatus;

/// Stable C ABI discriminants for [`MobileA11yAction`].
#[repr(i32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpA11yActionKind {
    Focus = 0,
    Click = 1,
    Increment = 2,
    Decrement = 3,
    SetValue = 4,
    ScrollIntoView = 5,
    Dismiss = 6,
}

impl TryFrom<i32> for OpA11yActionKind {
    type Error = A11yDispatchError;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Focus),
            1 => Ok(Self::Click),
            2 => Ok(Self::Increment),
            3 => Ok(Self::Decrement),
            4 => Ok(Self::SetValue),
            5 => Ok(Self::ScrollIntoView),
            6 => Ok(Self::Dismiss),
            other => Err(A11yDispatchError::UnknownActionKind(other)),
        }
    }
}

/// Structured errors for accessibility action dispatch.
#[derive(Debug, Error)]
pub enum A11yDispatchError {
    #[error("unknown accessibility action kind: {0}")]
    UnknownActionKind(i32),
    #[error("accessibility target node `{0}` was not found in the active scene")]
    NodeNotFound(String),
    #[error("accessibility action `{action}` is unsupported for node `{node_id}`")]
    UnsupportedForNode {
        action: &'static str,
        node_id: String,
    },
    #[error("accessibility translation error: {0}")]
    Translate(#[from] A11yError),
}

impl From<A11yDispatchError> for FfiError {
    fn from(err: A11yDispatchError) -> Self {
        let status = match &err {
            A11yDispatchError::UnknownActionKind(_)
            | A11yDispatchError::NodeNotFound(_)
            | A11yDispatchError::UnsupportedForNode { .. }
            | A11yDispatchError::Translate(_) => OpStatus::InvalidArg,
        };
        FfiError::new(status, err.to_string())
    }
}

/// Complete 7-action mobile & cross-platform accessibility intent set.
#[derive(Clone, Debug, PartialEq)]
pub enum MobileA11yAction {
    Focus { schema_id: String },
    Click { schema_id: String },
    Increment { schema_id: String },
    Decrement { schema_id: String },
    SetValue { schema_id: String, value: String },
    ScrollIntoView { schema_id: String },
    Dismiss { schema_id: Option<String> },
}

impl TryFrom<A11yActionIntent> for MobileA11yAction {
    type Error = A11yDispatchError;

    fn try_from(intent: A11yActionIntent) -> Result<Self, Self::Error> {
        match intent {
            A11yActionIntent::Focus { schema_id } => Ok(Self::Focus { schema_id }),
            A11yActionIntent::Click { schema_id } => Ok(Self::Click { schema_id }),
            A11yActionIntent::Increment { schema_id } => Ok(Self::Increment { schema_id }),
            A11yActionIntent::Decrement { schema_id } => Ok(Self::Decrement { schema_id }),
            A11yActionIntent::SetValue { schema_id, value } => {
                Ok(Self::SetValue { schema_id, value })
            }
            A11yActionIntent::SetNumericValue { schema_id, value } => Ok(Self::SetValue {
                schema_id,
                value: format!("{value}"),
            }),
            A11yActionIntent::ScrollIntoView { schema_id } => {
                Ok(Self::ScrollIntoView { schema_id })
            }
            A11yActionIntent::Blur { schema_id } | A11yActionIntent::Collapse { schema_id } => {
                Ok(Self::Dismiss {
                    schema_id: Some(schema_id),
                })
            }
            A11yActionIntent::Expand { schema_id } => Ok(Self::Click { schema_id }),
        }
    }
}

/// Per-session accessibility state synchronized across mobile shells.
#[derive(Debug, Default)]
pub(crate) struct MobileA11yState {
    pub focused_node: Option<String>,
    pub preferences: A11yPreferences,
    pub live_queue: LiveAnnounceQueue,
    #[allow(dead_code)]
    pub last_action: Option<MobileA11yAction>,
}

/// Translate an [`accesskit::ActionRequest`] using `id_map` and dispatch it
/// onto `session`.
#[allow(dead_code)]
pub(crate) fn dispatch_accesskit_request(
    session: &mut Session,
    request: &ActionRequest,
    id_map: &HashMap<AccessNodeId, String>,
) -> FfiResult<()> {
    let intent = translate_action_request(request, id_map).map_err(A11yDispatchError::from)?;
    let action = MobileA11yAction::try_from(intent)?;
    dispatch_mobile_action(session, action)
}

/// Dispatch one [`MobileA11yAction`] onto `session` on the engine owner thread.
pub(crate) fn dispatch_mobile_action(
    session: &mut Session,
    action: MobileA11yAction,
) -> FfiResult<()> {
    session.a11y.last_action = Some(action.clone());
    match action {
        MobileA11yAction::Focus { schema_id } => {
            let kind = find_node_kind(session, &schema_id)?;
            session.a11y.focused_node = Some(schema_id.clone());
            session.selected = Some(schema_id.clone());
            if matches!(kind, NodeKind::Text)
                && session.state.start_text_edit(NodeId::new(&schema_id))
            {
                session.rebuild_scene();
                session.focus_changed(true, 0, 0);
            }
            session.request_redraw();
            Ok(())
        }
        MobileA11yAction::Click { schema_id } => {
            let kind = find_node_kind(session, &schema_id)?;
            session.a11y.focused_node = Some(schema_id.clone());
            if matches!(kind, NodeKind::Text)
                && session.state.start_text_edit(NodeId::new(&schema_id))
            {
                session.rebuild_scene();
                session.selected = None;
                session.focus_changed(true, 0, 0);
            } else {
                session.selected = Some(schema_id);
            }
            session.request_redraw();
            Ok(())
        }
        MobileA11yAction::Increment { schema_id } => step_numeric_or_zoom(session, &schema_id, 1.0),
        MobileA11yAction::Decrement { schema_id } => {
            step_numeric_or_zoom(session, &schema_id, -1.0)
        }
        MobileA11yAction::SetValue { schema_id, value } => {
            let kind = find_node_kind(session, &schema_id)?;
            if !matches!(kind, NodeKind::Text) {
                return Err(A11yDispatchError::UnsupportedForNode {
                    action: "SetValue",
                    node_id: schema_id,
                }
                .into());
            }
            let editing_same = session
                .state
                .ui
                .text_editing
                .as_ref()
                .map(|id| id.as_str() == schema_id.as_str())
                .unwrap_or(false);
            if !editing_same {
                let _ = session.state.start_text_edit(NodeId::new(&schema_id));
            }
            let now_ms = session.now_ms;
            let len = session.state.ui.text_edit_input.text().len();
            session.state.text_edit_select_range(0, len, now_ms);
            session.state.text_edit_insert(&value, now_ms);
            session.a11y.focused_node = Some(schema_id);
            session
                .a11y
                .live_queue
                .announce_polite(format!("Updated text to {value}"));
            session.rebuild_scene();
            session.request_redraw();
            Ok(())
        }
        MobileA11yAction::ScrollIntoView { schema_id } => {
            let bounds = find_node_bounds(session, &schema_id)?;
            let (vw, vh) = session.safe_area_viewport();
            let center_doc_x = bounds.origin.x + bounds.size.x * 0.5;
            let center_doc_y = bounds.origin.y + bounds.size.y * 0.5;
            session.viewport_origin = Point2D::new(
                vw * 0.5 - center_doc_x * session.zoom,
                vh * 0.5 - center_doc_y * session.zoom,
            );
            session.user_interacted = true;
            session.a11y.focused_node = Some(schema_id);
            session.request_redraw();
            Ok(())
        }
        MobileA11yAction::Dismiss { schema_id } => {
            let _ = schema_id;
            if session.state.text_edit_commit() {
                session.rebuild_scene();
                session.focus_changed(false, 0, 0);
            }
            #[cfg(feature = "editor")]
            if let Some(host) = session.editor.as_mut() {
                let _ = host.dismiss_soft_keyboard_focus();
            }
            session.selected = None;
            session.a11y.focused_node = None;
            session.request_redraw();
            Ok(())
        }
    }
}

fn find_node_kind(session: &Session, schema_id: &str) -> FfiResult<NodeKind> {
    let page = session
        .scene
        .active_page()
        .ok_or_else(|| A11yDispatchError::NodeNotFound(schema_id.to_owned()))?;
    let node = crate::render::find_node(&page.children, schema_id)
        .ok_or_else(|| A11yDispatchError::NodeNotFound(schema_id.to_owned()))?;
    Ok(node.kind.clone())
}

fn find_node_bounds(session: &Session, schema_id: &str) -> FfiResult<op_editor_ui::Rect> {
    let page = session
        .scene
        .active_page()
        .ok_or_else(|| A11yDispatchError::NodeNotFound(schema_id.to_owned()))?;
    let node = crate::render::find_node(&page.children, schema_id)
        .ok_or_else(|| A11yDispatchError::NodeNotFound(schema_id.to_owned()))?;
    Ok(node.bounds)
}

fn step_numeric_or_zoom(session: &mut Session, schema_id: &str, delta: f64) -> FfiResult<()> {
    if schema_id.is_empty() || schema_id == "root" || schema_id == "canvas" {
        let factor = if delta > 0.0 { 1.1 } else { 1.0 / 1.1 };
        session.zoom =
            (session.zoom * factor).clamp(crate::input::MIN_ZOOM, crate::input::MAX_ZOOM);
        session.user_interacted = true;
        session.request_redraw();
        return Ok(());
    }
    let kind = find_node_kind(session, schema_id)?;
    if matches!(kind, NodeKind::Text) {
        let current = session
            .scene
            .active_page()
            .and_then(|page| crate::render::find_node(&page.children, schema_id))
            .and_then(|node| node.text.as_deref())
            .unwrap_or("0");
        let parsed = current.trim().parse::<f64>().unwrap_or(0.0);
        let next = parsed + delta;
        let formatted = if (next - next.round()).abs() < 1e-6 {
            format!("{}", next.round() as i64)
        } else {
            format!("{next:.2}")
        };
        return dispatch_mobile_action(
            session,
            MobileA11yAction::SetValue {
                schema_id: schema_id.to_owned(),
                value: formatted,
            },
        );
    }
    // Non-text adjustable node: step viewport zoom deterministically.
    let factor = if delta > 0.0 { 1.1 } else { 1.0 / 1.1 };
    session.zoom = (session.zoom * factor).clamp(crate::input::MIN_ZOOM, crate::input::MAX_ZOOM);
    session.user_interacted = true;
    session.request_redraw();
    Ok(())
}

/// Dispatch an accessibility action (`OpA11yActionKind`) targeting `node_id`.
///
/// # Safety
///
/// `engine` must be live; non-null byte slices must cover their declared lengths.
#[no_mangle]
pub unsafe extern "C" fn op_a11y_dispatch_action(
    engine: *mut crate::OpEngine,
    action_kind: i32,
    node_id_ptr: *const u8,
    node_id_len: usize,
    value_ptr: *const u8,
    value_len: usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let kind = OpA11yActionKind::try_from(action_kind)?;
            let node_id = read_utf8(node_id_ptr, node_id_len, STRING_CAP, "a11y node id")?;
            let value = read_utf8(value_ptr, value_len, STRING_CAP, "a11y action value")?;
            let action = match kind {
                OpA11yActionKind::Focus => MobileA11yAction::Focus { schema_id: node_id },
                OpA11yActionKind::Click => MobileA11yAction::Click { schema_id: node_id },
                OpA11yActionKind::Increment => MobileA11yAction::Increment { schema_id: node_id },
                OpA11yActionKind::Decrement => MobileA11yAction::Decrement { schema_id: node_id },
                OpA11yActionKind::SetValue => MobileA11yAction::SetValue {
                    schema_id: node_id,
                    value,
                },
                OpA11yActionKind::ScrollIntoView => {
                    MobileA11yAction::ScrollIntoView { schema_id: node_id }
                }
                OpA11yActionKind::Dismiss => MobileA11yAction::Dismiss {
                    schema_id: (!node_id.is_empty()).then_some(node_id),
                },
            };
            dispatch_mobile_action(session, action)
        })
    }
}

/// Synchronize OS accessibility preferences (reduced motion, high contrast,
/// Dynamic Type / font scale factor) into the engine session.
///
/// # Safety
///
/// `engine` must be live and called on its owner thread.
#[no_mangle]
pub unsafe extern "C" fn op_a11y_set_preferences(
    engine: *mut crate::OpEngine,
    prefers_reduced_motion: bool,
    prefers_high_contrast: bool,
    text_scale_factor: f32,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            if !(text_scale_factor.is_finite() && text_scale_factor > 0.0) {
                return Err(FfiError::invalid(
                    "text_scale_factor must be finite and positive",
                ));
            }
            session.a11y.preferences = A11yPreferences {
                prefers_reduced_motion,
                prefers_high_contrast,
                text_scale_factor: text_scale_factor.clamp(0.5, 4.0),
            };
            session.request_redraw();
            Ok(())
        })
    }
}

/// Copy the currently focused accessibility node id into `buffer` (UTF-8, not
/// NUL-terminated; empty when nothing is focused).
///
/// # Safety
///
/// `engine` must be live; `required` must be writable and non-null `buffer`
/// must cover `capacity` bytes.
#[no_mangle]
pub unsafe extern "C" fn op_a11y_focused_node(
    engine: *mut crate::OpEngine,
    buffer: *mut u8,
    capacity: usize,
    required: *mut usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let id = session.a11y.focused_node.as_deref().unwrap_or("");
            write_bytes(id.as_bytes(), buffer, capacity, required)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desc::{Callbacks, CreateOptions};
    use jian_a11y::accesskit::{Action, ActionData, TreeId};

    fn sample_session() -> Session {
        let doc = serde_json::json!({
            "version": "1.0.0",
            "children": [
                {
                    "type": "rectangle",
                    "id": "btn_save",
                    "x": 500,
                    "y": 600,
                    "width": 120,
                    "height": 48,
                    "fill": [{"type": "solid", "color": "#4F46E5"}]
                },
                {
                    "type": "text",
                    "id": "counter",
                    "x": 40,
                    "y": 80,
                    "width": 160,
                    "height": 36,
                    "content": "10",
                    "fontSize": 18
                }
            ]
        })
        .to_string();
        Session::new(CreateOptions {
            document: doc,
            width: 390.0,
            height: 844.0,
            dpr: 2.0,
            callbacks: Callbacks::default(),
            asset_base: None,
            #[cfg(feature = "editor")]
            editor_mode: false,
            #[cfg(feature = "editor")]
            documents_root: None,
        })
        .expect("session")
    }

    #[test]
    fn dispatches_all_seven_a11y_actions_deterministically() {
        let mut session = sample_session();

        dispatch_mobile_action(
            &mut session,
            MobileA11yAction::Focus {
                schema_id: "btn_save".into(),
            },
        )
        .expect("focus");
        assert_eq!(session.a11y.focused_node.as_deref(), Some("btn_save"));
        assert_eq!(session.selected.as_deref(), Some("btn_save"));

        dispatch_mobile_action(
            &mut session,
            MobileA11yAction::Click {
                schema_id: "counter".into(),
            },
        )
        .expect("click text");
        assert!(session.state.ui.text_editing.is_some());

        dispatch_mobile_action(
            &mut session,
            MobileA11yAction::Increment {
                schema_id: "counter".into(),
            },
        )
        .expect("increment");
        assert_eq!(session.state.ui.text_edit_input.text(), "11");

        dispatch_mobile_action(
            &mut session,
            MobileA11yAction::Decrement {
                schema_id: "counter".into(),
            },
        )
        .expect("decrement");
        assert_eq!(session.state.ui.text_edit_input.text(), "10");

        dispatch_mobile_action(
            &mut session,
            MobileA11yAction::SetValue {
                schema_id: "counter".into(),
                value: "42".into(),
            },
        )
        .expect("set value");
        assert_eq!(session.state.ui.text_edit_input.text(), "42");

        let origin_before = session.viewport_origin;
        dispatch_mobile_action(
            &mut session,
            MobileA11yAction::ScrollIntoView {
                schema_id: "btn_save".into(),
            },
        )
        .expect("scroll into view");
        assert_ne!(session.viewport_origin, origin_before);

        dispatch_mobile_action(&mut session, MobileA11yAction::Dismiss { schema_id: None })
            .expect("dismiss");
        assert!(session.state.ui.text_editing.is_none());
        assert!(session.a11y.focused_node.is_none());
    }

    #[test]
    fn accesskit_action_request_bridges_into_session() {
        let mut session = sample_session();
        let mut id_map = HashMap::new();
        id_map.insert(AccessNodeId(7), "counter".to_owned());
        let req = ActionRequest {
            action: Action::SetValue,
            target_tree: TreeId::ROOT,
            target_node: AccessNodeId(7),
            data: Some(ActionData::Value("99".into())),
        };
        dispatch_accesskit_request(&mut session, &req, &id_map).expect("dispatch");
        assert_eq!(session.state.ui.text_edit_input.text(), "99");
    }
}
