//! Mobile accessibility tree snapshot, spatial hit-testing, and action entry
//! points (`op_a11y_tree_snapshot_json`, `op_a11y_hit_test`,
//! `op_a11y_perform_action`) for iOS VoiceOver (`UIAccessibilityContainer`),
//! Android TalkBack (`AccessibilityNodeProvider`), and HarmonyOS NEXT
//! (`ArkUI_AccessibilityProvider`).
//!
//! Projects the active page's visible [`SceneNode`] tree into surface-logical
//! coordinates (applying `viewport_origin` + `zoom` + safe-area insets) so
//! platform screen readers can navigate and hit-test live canvas objects.

use serde_json::{json, Value};

use crate::a11y_actions::op_a11y_dispatch_action;
use crate::error::{write_bytes, FfiError};
use crate::lifecycle::{call_session, Session};
use crate::OpStatus;
use op_editor_core::walkers::find_node;
use op_editor_core::{NodeId as CoreNodeId, PenNodeExt};
use op_editor_ui::layout_scene::{NodeKind, SceneNode};

/// Canonical root node identifier emitted by [`build_a11y_tree_snapshot_json`].
pub const A11Y_CANVAS_ROOT_ID: &str = "canvas_root";

/// Convert a document-space [`op_editor_ui::Rect`] into surface-logical points
/// (`x, y, width, height`) using the session's live viewport transform.
fn doc_to_surface_logical(session: &Session, doc: op_editor_ui::Rect) -> (f32, f32, f32, f32) {
    let x = session.insets.left + session.viewport_origin.x + doc.origin.x * session.zoom;
    let y = session.insets.top + session.viewport_origin.y + doc.origin.y * session.zoom;
    let w = (doc.size.x * session.zoom).max(0.0);
    let h = (doc.size.y * session.zoom).max(0.0);
    (x, y, w, h)
}

fn role_for_kind(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame | NodeKind::Group => "group",
        NodeKind::Text => "text",
        NodeKind::Other(name) if name.eq_ignore_ascii_case("image") => "image",
        NodeKind::Other(name) if name.eq_ignore_ascii_case("icon_font") => "image",
        NodeKind::Rect
        | NodeKind::Ellipse
        | NodeKind::Polygon
        | NodeKind::Line
        | NodeKind::Path
        | NodeKind::Other(_) => "graphic",
    }
}

fn label_for_node(session: &Session, node: &SceneNode) -> String {
    if let Some(doc_name) = CoreNodeId::new_opt(node.id.as_str())
        .and_then(|id| find_node(session.state.active_children(), &id))
        .and_then(|pen| pen.base().name.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        return doc_name.to_owned();
    }
    if let Some(text) = node.text.as_deref() {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.chars().take(120).collect();
        }
    }
    format!("{} ({})", node.kind.label(), node.id)
}

fn actions_for_kind(kind: &NodeKind) -> Vec<&'static str> {
    match kind {
        NodeKind::Text => vec![
            "focus",
            "click",
            "set_value",
            "increment",
            "decrement",
            "scroll_into_view",
            "dismiss",
        ],
        _ => vec!["focus", "click", "scroll_into_view", "dismiss"],
    }
}

fn collect_scene_nodes(
    session: &Session,
    parent_id: &str,
    children: &[SceneNode],
    out: &mut Vec<Value>,
) -> Vec<String> {
    let mut direct_ids = Vec::with_capacity(children.len());
    for node in children {
        if node.opacity <= 0.0 || node.composite_opacity <= 0.0 {
            continue;
        }
        let (x, y, width, height) = doc_to_surface_logical(session, node.bounds);
        if width <= 0.0 && height <= 0.0 && node.children.is_empty() {
            continue;
        }
        direct_ids.push(node.id.clone());
        let child_ids = collect_scene_nodes(session, &node.id, &node.children, out);
        let focused = session.a11y.focused_node.as_deref() == Some(node.id.as_str());
        let selected = session.selected.as_deref() == Some(node.id.as_str());
        let label = label_for_node(session, node);
        let value = node.text.clone();
        out.push(json!({
            "id": node.id,
            "parent_id": parent_id,
            "role": role_for_kind(&node.kind),
            "label": label,
            "value": value,
            "bounds": {
                "x": x,
                "y": y,
                "width": width,
                "height": height,
            },
            "focused": focused,
            "selected": selected,
            "enabled": true,
            "actions": actions_for_kind(&node.kind),
            "children": child_ids,
        }));
    }
    direct_ids
}

/// Build the compact UTF-8 JSON accessibility tree snapshot for `session`.
pub(crate) fn build_a11y_tree_snapshot_json(session: &Session) -> String {
    let (vw, vh) = session.logical;
    let mut descendants = Vec::new();
    let root_children = session
        .scene
        .active_page()
        .map(|page| {
            collect_scene_nodes(
                session,
                A11Y_CANVAS_ROOT_ID,
                &page.children,
                &mut descendants,
            )
        })
        .unwrap_or_default();

    let mut nodes = Vec::with_capacity(descendants.len() + 1);
    nodes.push(json!({
        "id": A11Y_CANVAS_ROOT_ID,
        "parent_id": Value::Null,
        "role": "canvas",
        "label": "OpenPencil Canvas",
        "value": Value::Null,
        "bounds": {
            "x": 0.0,
            "y": 0.0,
            "width": vw,
            "height": vh,
        },
        "focused": session.a11y.focused_node.is_none(),
        "selected": false,
        "enabled": true,
        "actions": ["focus", "increment", "decrement", "dismiss"],
        "children": root_children,
    }));
    nodes.extend(descendants);

    json!({
        "root_id": A11Y_CANVAS_ROOT_ID,
        "focused_id": session.a11y.focused_node,
        "viewport": {
            "width": vw,
            "height": vh,
            "dpr": session.dpr,
        },
        "preferences": {
            "prefers_reduced_motion": session.a11y.preferences.prefers_reduced_motion,
            "prefers_high_contrast": session.a11y.preferences.prefers_high_contrast,
            "text_scale_factor": session.a11y.preferences.text_scale_factor,
        },
        "nodes": nodes,
    })
    .to_string()
}

fn hit_test_nodes<'a>(
    session: &Session,
    children: &'a [SceneNode],
    logical_x: f32,
    logical_y: f32,
) -> Option<&'a str> {
    // Reverse order: last painted child sits topmost visually.
    for node in children.iter().rev() {
        if node.opacity <= 0.0 || node.composite_opacity <= 0.0 {
            continue;
        }
        if let Some(hit) = hit_test_nodes(session, &node.children, logical_x, logical_y) {
            return Some(hit);
        }
        let (x, y, width, height) = doc_to_surface_logical(session, node.bounds);
        if width > 0.0
            && height > 0.0
            && logical_x >= x
            && logical_x <= x + width
            && logical_y >= y
            && logical_y <= y + height
        {
            return Some(node.id.as_str());
        }
    }
    None
}

/// Hit-test the topmost visible accessible node at `(logical_x, logical_y)` in
/// surface-logical coordinates.
pub(crate) fn hit_test_a11y_node(
    session: &Session,
    logical_x: f32,
    logical_y: f32,
) -> Option<String> {
    let page = session.scene.active_page()?;
    hit_test_nodes(session, &page.children, logical_x, logical_y).map(str::to_owned)
}

/// Serialize the active accessibility tree snapshot as UTF-8 JSON into
/// `buffer` (not NUL-terminated). Pass `NULL`/`0` to query `*required`.
///
/// # Safety
///
/// `engine` must be live and called on its owner thread; `required` must be
/// writable and non-null `buffer` must cover `capacity` bytes.
#[no_mangle]
pub unsafe extern "C" fn op_a11y_tree_snapshot_json(
    engine: *mut crate::OpEngine,
    buffer: *mut u8,
    capacity: usize,
    required: *mut usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let json = build_a11y_tree_snapshot_json(session);
            write_bytes(json.as_bytes(), buffer, capacity, required)
        })
    }
}

/// Hit-test the accessibility tree at surface-logical `(logical_x, logical_y)`
/// and copy the matched node id into `buffer` (UTF-8, not NUL-terminated;
/// empty with `*required == 0` when nothing matched).
///
/// # Safety
///
/// `engine` must be live and called on its owner thread; `required` must be
/// writable and non-null `buffer` must cover `capacity` bytes.
#[no_mangle]
pub unsafe extern "C" fn op_a11y_hit_test(
    engine: *mut crate::OpEngine,
    logical_x: f32,
    logical_y: f32,
    buffer: *mut u8,
    capacity: usize,
    required: *mut usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            if !(logical_x.is_finite() && logical_y.is_finite()) {
                return Err(FfiError::invalid(
                    "a11y hit-test coordinates must be finite",
                ));
            }
            let hit = hit_test_a11y_node(session, logical_x, logical_y);
            let bytes = hit.as_deref().unwrap_or("").as_bytes();
            write_bytes(bytes, buffer, capacity, required)
        })
    }
}

/// Perform an accessibility action (`OpA11yActionKind`) targeting `node_id`.
/// Canonical cross-platform alias for [`op_a11y_dispatch_action`].
///
/// # Safety
///
/// `engine` must be live; non-null byte slices must cover their declared lengths.
#[no_mangle]
pub unsafe extern "C" fn op_a11y_perform_action(
    engine: *mut crate::OpEngine,
    action_kind: i32,
    node_id_ptr: *const u8,
    node_id_len: usize,
    value_ptr: *const u8,
    value_len: usize,
) -> OpStatus {
    unsafe {
        op_a11y_dispatch_action(
            engine,
            action_kind,
            node_id_ptr,
            node_id_len,
            value_ptr,
            value_len,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y_actions::OpA11yActionKind;
    use crate::desc::{Callbacks, CreateOptions};
    use crate::OpCreateDesc;
    use std::ptr;

    fn sample_doc_json() -> String {
        serde_json::json!({
            "version": "1.0.0",
            "children": [
                {
                    "type": "frame",
                    "id": "card_root",
                    "name": "Hero Card",
                    "x": 20,
                    "y": 40,
                    "width": 300,
                    "height": 200,
                    "fill": [{"type": "solid", "color": "#FFFFFF"}],
                    "children": [
                        {
                            "type": "text",
                            "id": "headline",
                            "name": "Headline",
                            "x": 16,
                            "y": 24,
                            "width": 200,
                            "height": 40,
                            "content": "Welcome",
                            "fontSize": 20
                        }
                    ]
                }
            ]
        })
        .to_string()
    }

    fn sample_session() -> Session {
        let mut session = Session::new(CreateOptions {
            document: sample_doc_json(),
            width: 390.0,
            height: 844.0,
            dpr: 2.0,
            callbacks: Callbacks::default(),
            asset_base: None,
            #[cfg(feature = "editor")]
            editor_mode: false,
            #[cfg(feature = "editor")]
            storage_root: None,
            #[cfg(feature = "editor")]
            documents_root: None,
        })
        .expect("create session");
        session.viewport_origin = op_editor_ui::Point2D::ZERO;
        session.zoom = 1.0;
        session
    }

    #[test]
    fn snapshot_json_projects_visible_nodes_and_bounds() {
        let session = sample_session();
        let raw = build_a11y_tree_snapshot_json(&session);
        let parsed: Value = serde_json::from_str(&raw).expect("valid snapshot JSON");
        assert_eq!(parsed["root_id"], A11Y_CANVAS_ROOT_ID);
        let nodes = parsed["nodes"].as_array().expect("nodes array");
        assert!(nodes.len() >= 3);
        let headline = nodes
            .iter()
            .find(|n| n["id"] == "headline")
            .expect("headline node");
        assert_eq!(headline["role"], "text");
        assert_eq!(headline["label"], "Headline");
        assert_eq!(headline["value"], "Welcome");
        assert_eq!(headline["parent_id"], "card_root");
        assert!(headline["bounds"]["width"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn hit_test_returns_topmost_child_over_parent_and_none_on_background() {
        let session = sample_session();
        let headline = session
            .scene
            .active_page()
            .and_then(|p| crate::render::find_node(&p.children, "headline"))
            .expect("headline");
        let cx = headline.bounds.origin.x + headline.bounds.size.x * 0.5;
        let cy = headline.bounds.origin.y + headline.bounds.size.y * 0.5;
        assert_eq!(
            hit_test_a11y_node(&session, cx, cy).as_deref(),
            Some("headline")
        );
        assert_eq!(hit_test_a11y_node(&session, 380.0, 820.0), None);
    }

    #[test]
    fn c_abi_snapshot_hit_test_and_perform_action_round_trip() {
        let doc = sample_doc_json();
        let desc = OpCreateDesc {
            size: std::mem::size_of::<OpCreateDesc>(),
            doc_ptr: doc.as_ptr(),
            doc_len: doc.len(),
            width: 390.0,
            height: 844.0,
            dpr: 2.0,
            callbacks: ptr::null(),
            asset_base_ptr: ptr::null(),
            asset_base_len: 0,
            mode: 0,
            storage_root_ptr: ptr::null(),
            storage_root_len: 0,
            documents_root_ptr: ptr::null(),
            documents_root_len: 0,
        };
        let mut engine: *mut crate::OpEngine = ptr::null_mut();
        assert_eq!(
            unsafe { crate::op_create(&desc, &mut engine) },
            OpStatus::Ok
        );

        // Two-phase snapshot read.
        let mut required = 0usize;
        assert_eq!(
            unsafe { op_a11y_tree_snapshot_json(engine, ptr::null_mut(), 0, &mut required) },
            OpStatus::Ok
        );
        assert!(required > 32);
        let mut buf = vec![0u8; required];
        let mut written = 0usize;
        assert_eq!(
            unsafe {
                op_a11y_tree_snapshot_json(engine, buf.as_mut_ptr(), buf.len(), &mut written)
            },
            OpStatus::Ok
        );
        let json_str = std::str::from_utf8(&buf[..written]).expect("utf8 json");
        let parsed: Value = serde_json::from_str(json_str).expect("parse json");
        let headline = parsed["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "headline")
            .expect("headline");
        let hx = (headline["bounds"]["x"].as_f64().unwrap()
            + headline["bounds"]["width"].as_f64().unwrap() * 0.5) as f32;
        let hy = (headline["bounds"]["y"].as_f64().unwrap()
            + headline["bounds"]["height"].as_f64().unwrap() * 0.5) as f32;

        // Hit-test the reported surface-logical bounds.
        let mut hit_req = 0usize;
        assert_eq!(
            unsafe { op_a11y_hit_test(engine, hx, hy, ptr::null_mut(), 0, &mut hit_req) },
            OpStatus::Ok
        );
        let mut hit_buf = vec![0u8; hit_req];
        let mut hit_written = 0usize;
        assert_eq!(
            unsafe {
                op_a11y_hit_test(
                    engine,
                    hx,
                    hy,
                    hit_buf.as_mut_ptr(),
                    hit_buf.len(),
                    &mut hit_written,
                )
            },
            OpStatus::Ok
        );
        assert_eq!(&hit_buf[..hit_written], b"headline");

        // Perform Focus + SetValue via op_a11y_perform_action.
        assert_eq!(
            unsafe {
                op_a11y_perform_action(
                    engine,
                    OpA11yActionKind::SetValue as i32,
                    b"headline".as_ptr(),
                    8,
                    b"Updated".as_ptr(),
                    7,
                )
            },
            OpStatus::Ok
        );
        assert_eq!(unsafe { crate::op_destroy(engine) }, OpStatus::Ok);
    }
}
