//! Host-testable incremental Android accessibility diff bridge powered by
//! [`jian_a11y::AndroidAccessibilityAdapter::apply_tree_update_diff`] (plus
//! native `accesskit_android 0.7.5` bridge integration on `target_os = "android"`).
//!
//! Translates the JSON tree snapshot emitted by `op_a11y_tree_snapshot_json`
//! into an [`accesskit::TreeUpdate`], diffs it against the engine handle's
//! previous virtual-view tree, and queues only granular TalkBack
//! `AccessibilityEvent`s (`NodeAdded`, `NodeRemoved`, `SubtreeChanged`,
//! `TextChanged`, `SelectionChanged`, `FocusChanged`). Idle frames emit zero
//! events.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use jian_a11y::accesskit::{Action, Node, NodeId, Rect, Role, Tree, TreeId, TreeUpdate};
use jian_a11y::{
    AndroidA11yDiffKind, AndroidA11yDiffSummary, AndroidAccessibilityAdapter,
    ACCESSKIT_ANDROID_CRATE_VERSION, ANDROID_HOST_VIEW_ID,
};
use serde_json::{json, Value};

fn adapters() -> &'static Mutex<HashMap<i64, AndroidAccessibilityAdapter>> {
    static ADAPTERS: OnceLock<Mutex<HashMap<i64, AndroidAccessibilityAdapter>>> = OnceLock::new();
    ADAPTERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Returns `(accesskit_android_version, compiled_for_android)` metadata from
/// `jian-a11y`.
pub const fn android_a11y_backend_info() -> (&'static str, bool) {
    (
        ACCESSKIT_ANDROID_CRATE_VERSION,
        jian_a11y::is_accesskit_android_compiled(),
    )
}

/// Construct a native `accesskit_android 0.7.5` bridge on Android builds.
#[cfg(target_os = "android")]
pub fn new_native_accesskit_bridge() -> jian_a11y::android_accesskit::AndroidAccessKitBridge {
    jian_a11y::android_accesskit::AndroidAccessKitBridge::new()
}

/// Drop the per-engine [`AndroidAccessibilityAdapter`] when an engine handle
/// is destroyed so no stale virtual-view state leaks across engine lifecycles.
pub fn clear_a11y_adapter(engine_handle: i64) {
    adapters()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&engine_handle);
}

/// Deterministically hash a schema node id into a non-zero `accesskit::NodeId`.
fn stable_ak_node_id(schema_id: &str) -> NodeId {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    for byte in schema_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    NodeId(hash.max(1))
}

fn role_from_str(role: &str) -> Role {
    match role {
        "text" => Role::TextInput,
        "image" => Role::Image,
        "button" => Role::Button,
        "group" => Role::Group,
        "canvas" | "root" => Role::Canvas,
        _ => Role::GraphicsObject,
    }
}

fn diff_kind_label(kind: AndroidA11yDiffKind) -> &'static str {
    match kind {
        AndroidA11yDiffKind::NodeAdded => "NodeAdded",
        AndroidA11yDiffKind::NodeRemoved => "NodeRemoved",
        AndroidA11yDiffKind::SubtreeChanged => "SubtreeChanged",
        AndroidA11yDiffKind::FocusChanged => "FocusChanged",
        AndroidA11yDiffKind::TextChanged => "TextChanged",
        AndroidA11yDiffKind::SelectionChanged => "SelectionChanged",
    }
}

/// Parse an `op_a11y_tree_snapshot_json` payload into an [`accesskit::TreeUpdate`]
/// and reverse `NodeId -> schema_id` map suitable for
/// [`AndroidAccessibilityAdapter::apply_tree_update_diff`].
pub fn snapshot_json_to_tree_update(
    snapshot_json: &str,
) -> Option<(TreeUpdate, HashMap<NodeId, String>)> {
    let root: Value = serde_json::from_str(snapshot_json).ok()?;
    let root_schema_id = root
        .get("root_id")
        .and_then(Value::as_str)
        .unwrap_or("canvas_root");
    let focused_schema_id = root.get("focused_id").and_then(Value::as_str);
    let raw_nodes = root.get("nodes").and_then(Value::as_array)?;
    if raw_nodes.is_empty() {
        return None;
    }

    let mut id_map = HashMap::with_capacity(raw_nodes.len());
    let mut ak_nodes = Vec::with_capacity(raw_nodes.len());

    for entry in raw_nodes {
        let Some(schema_id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        let ak_id = stable_ak_node_id(schema_id);
        id_map.insert(ak_id, schema_id.to_owned());

        let role = role_from_str(
            entry
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("graphic"),
        );
        let mut node = Node::new(role);
        if let Some(label) = entry.get("label").and_then(Value::as_str) {
            if !label.is_empty() {
                node.set_label(label.to_owned());
            }
        }
        if let Some(value) = entry.get("value").and_then(Value::as_str) {
            node.set_value(value.to_owned());
        }
        if let Some(bounds) = entry.get("bounds").and_then(Value::as_object) {
            let x = bounds.get("x").and_then(Value::as_f64).unwrap_or(0.0);
            let y = bounds.get("y").and_then(Value::as_f64).unwrap_or(0.0);
            let w = bounds.get("width").and_then(Value::as_f64).unwrap_or(0.0);
            let h = bounds.get("height").and_then(Value::as_f64).unwrap_or(0.0);
            node.set_bounds(Rect {
                x0: x,
                y0: y,
                x1: x + w.max(0.0),
                y1: y + h.max(0.0),
            });
        }
        if entry.get("enabled").and_then(Value::as_bool) == Some(false) {
            node.set_disabled();
        }
        if entry.get("selected").and_then(Value::as_bool) == Some(true) {
            node.set_selected(true);
        }
        if let Some(actions) = entry.get("actions").and_then(Value::as_array) {
            for act in actions.iter().filter_map(Value::as_str) {
                match act {
                    "focus" => node.add_action(Action::Focus),
                    "click" => node.add_action(Action::Click),
                    "set_value" => node.add_action(Action::SetValue),
                    "increment" => node.add_action(Action::Increment),
                    "decrement" => node.add_action(Action::Decrement),
                    "scroll_into_view" => node.add_action(Action::ScrollIntoView),
                    _ => {}
                }
            }
        }
        if let Some(children) = entry.get("children").and_then(Value::as_array) {
            let child_ids: Vec<NodeId> = children
                .iter()
                .filter_map(Value::as_str)
                .map(stable_ak_node_id)
                .collect();
            node.set_children(child_ids);
        }
        ak_nodes.push((ak_id, node));
    }

    let root_ak_id = stable_ak_node_id(root_schema_id);
    let focus_ak_id = focused_schema_id
        .map(stable_ak_node_id)
        .filter(|id| id_map.contains_key(id))
        .unwrap_or(root_ak_id);

    let update = TreeUpdate {
        nodes: ak_nodes,
        tree: Some(Tree::new(root_ak_id)),
        tree_id: TreeId::ROOT,
        focus: focus_ak_id,
    };
    Some((update, id_map))
}

/// Apply an `op_a11y_tree_snapshot_json` update to the engine handle's
/// [`AndroidAccessibilityAdapter`] via incremental diffing and return the
/// diff summary.
pub fn sync_a11y_snapshot_and_diff(
    engine_handle: i64,
    snapshot_json: &str,
) -> AndroidA11yDiffSummary {
    let Some((update, id_map)) = snapshot_json_to_tree_update(snapshot_json) else {
        return AndroidA11yDiffSummary::default();
    };
    let mut table = adapters().lock().unwrap_or_else(|p| p.into_inner());
    let adapter = table.entry(engine_handle).or_default();
    adapter.apply_tree_update_diff(&update, Some(&id_map))
}

/// Drain all queued granular TalkBack events for `engine_handle` and serialize
/// them as a compact JSON array for `OpNative.nativeA11yDrainEvents`.
pub fn drain_a11y_events_json(engine_handle: i64) -> String {
    let mut table = adapters().lock().unwrap_or_else(|p| p.into_inner());
    let Some(adapter) = table.get_mut(&engine_handle) else {
        return "[]".to_owned();
    };
    let schema_by_vid: HashMap<i32, String> = adapter
        .nodes()
        .map(|n| (n.virtual_view_id, n.schema_id.clone()))
        .collect();
    let events = adapter.drain_events();
    let payload: Vec<Value> = events
        .into_iter()
        .map(|ev| {
            let schema_id = if ev.virtual_view_id == ANDROID_HOST_VIEW_ID {
                schema_by_vid
                    .get(&ANDROID_HOST_VIEW_ID)
                    .cloned()
                    .unwrap_or_else(|| "canvas_root".to_owned())
            } else {
                schema_by_vid
                    .get(&ev.virtual_view_id)
                    .cloned()
                    .unwrap_or_default()
            };
            json!({
                "event_type": ev.event_type as i32,
                "virtual_view_id": ev.virtual_view_id,
                "schema_id": schema_id,
                "content_change_types": ev.content_change_types(),
                "diff_kind": ev.diff_kind.map(diff_kind_label),
                "text": ev.text,
            })
        })
        .collect();
    Value::Array(payload).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jian_a11y::{AndroidA11yEventType, ANDROID_CONTENT_CHANGE_TYPE_SUBTREE};

    fn sample_snapshot(headline_text: &str, focused: Option<&str>, include_badge: bool) -> String {
        let mut nodes = vec![
            json!({
                "id": "canvas_root",
                "parent_id": null,
                "role": "canvas",
                "label": "Canvas",
                "value": null,
                "bounds": {"x": 0.0, "y": 0.0, "width": 390.0, "height": 844.0},
                "focused": focused.is_none(),
                "selected": false,
                "enabled": true,
                "actions": ["focus"],
                "children": if include_badge { vec!["headline", "badge"] } else { vec!["headline"] }
            }),
            json!({
                "id": "headline",
                "parent_id": "canvas_root",
                "role": "text",
                "label": "Headline",
                "value": headline_text,
                "bounds": {"x": 20.0, "y": 40.0, "width": 200.0, "height": 44.0},
                "focused": focused == Some("headline"),
                "selected": true,
                "enabled": true,
                "actions": ["focus", "click", "set_value"],
                "children": []
            }),
        ];
        if include_badge {
            nodes.push(json!({
                "id": "badge",
                "parent_id": "canvas_root",
                "role": "button",
                "label": "Save",
                "value": null,
                "bounds": {"x": 240.0, "y": 40.0, "width": 80.0, "height": 44.0},
                "focused": focused == Some("badge"),
                "selected": false,
                "enabled": true,
                "actions": ["focus", "click"],
                "children": []
            }));
        }
        json!({
            "root_id": "canvas_root",
            "focused_id": focused,
            "nodes": nodes,
        })
        .to_string()
    }

    #[test]
    fn incremental_diff_skips_idle_frames_and_emits_granular_talkback_events() {
        let handle = 9101;
        clear_a11y_adapter(handle);

        // 1. Initial tree emits NodeAdded + FocusChanged.
        let s1 = sample_snapshot("Hello", Some("headline"), true);
        let diff1 = sync_a11y_snapshot_and_diff(handle, &s1);
        assert_eq!(diff1.added.len(), 3);
        assert!(diff1.events_emitted >= 3);
        let drained1: Vec<Value> =
            serde_json::from_str(&drain_a11y_events_json(handle)).expect("valid json");
        assert!(drained1.iter().any(|e| {
            e["diff_kind"] == "NodeAdded"
                && e["content_change_types"] == u64::from(ANDROID_CONTENT_CHANGE_TYPE_SUBTREE)
        }));
        assert!(drained1
            .iter()
            .any(|e| e["event_type"] == AndroidA11yEventType::ViewFocused as i32));
        // Second drain is empty.
        assert_eq!(drain_a11y_events_json(handle), "[]");

        // 2. Identical snapshot (idle frame) emits 0 events.
        let diff_idle = sync_a11y_snapshot_and_diff(handle, &s1);
        assert!(diff_idle.is_empty());
        assert_eq!(diff_idle.events_emitted, 0);
        assert_eq!(drain_a11y_events_json(handle), "[]");

        // 3. Text edit emits ViewTextChanged + FocusChanged on badge.
        let s2 = sample_snapshot("Hello TalkBack", Some("badge"), true);
        let diff2 = sync_a11y_snapshot_and_diff(handle, &s2);
        assert!(!diff2.updated.is_empty());
        let drained2: Vec<Value> =
            serde_json::from_str(&drain_a11y_events_json(handle)).expect("valid json");
        assert!(drained2.iter().any(|e| {
            e["event_type"] == AndroidA11yEventType::ViewTextChanged as i32
                && e["schema_id"] == "headline"
                && e["text"] == "Hello TalkBack"
        }));
        assert!(drained2.iter().any(|e| {
            e["event_type"] == AndroidA11yEventType::ViewFocused as i32 && e["schema_id"] == "badge"
        }));

        // 4. Removing `badge` emits NodeRemoved.
        let s3 = sample_snapshot("Hello TalkBack", Some("headline"), false);
        let diff3 = sync_a11y_snapshot_and_diff(handle, &s3);
        assert_eq!(diff3.removed.len(), 1);
        let drained3: Vec<Value> =
            serde_json::from_str(&drain_a11y_events_json(handle)).expect("valid json");
        assert!(drained3.iter().any(|e| e["diff_kind"] == "NodeRemoved"));

        clear_a11y_adapter(handle);
        assert_eq!(drain_a11y_events_json(handle), "[]");
    }

    #[test]
    fn reports_accesskit_android_backend_metadata() {
        let (ver, compiled) = android_a11y_backend_info();
        assert_eq!(ver, "0.7.5");
        assert_eq!(compiled, cfg!(target_os = "android"));
    }
}
