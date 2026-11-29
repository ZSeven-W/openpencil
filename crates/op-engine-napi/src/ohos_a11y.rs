//! HarmonyOS NEXT (`ArkUI_AccessibilityProvider`) lifecycle & query bridge for
//! `op-engine-napi`, backed by `jian-platform::OhosA11yBridge` and `jian-a11y`.
//!
//! All query, search, focus-traversal, and action-translation logic is
//! host-testable on every target; raw `libace_ndk.z.so` registration and async
//! event dispatch live in [`crate::ohos_a11y_ndk`] under
//! `#[cfg(all(target_os = "linux", target_env = "ohos"))]`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

use jian_a11y::accesskit::TreeUpdate;
use jian_a11y::{LivePoliteness, OhosA11yAsyncEvent, OhosA11yElementInfo};
use jian_platform::{OhosA11yBridge, OhosSurfaceBridge, PhysicalSize, PlatformError};
use op_engine_ffi::OpA11yActionKind;

/// Official ArkUI NDK `ArkUI_Accessibility_ActionType` bitmask constants
/// verbatim from `<arkui/native_interface_accessibility.h>` (API 13+).
pub const OHOS_ACTION_CLICK: i32 = 0x0000_0010;
pub const OHOS_ACTION_LONG_CLICK: i32 = 0x0000_0020;
pub const OHOS_ACTION_ACCESSIBILITY_FOCUS: i32 = 0x0000_0040;
pub const OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS: i32 = 0x0000_0080;
pub const OHOS_ACTION_SCROLL_FORWARD: i32 = 0x0000_0100;
pub const OHOS_ACTION_SCROLL_BACKWARD: i32 = 0x0000_0200;
pub const OHOS_ACTION_SET_TEXT: i32 = 0x0000_4000;
/// `ArkUI_AccessibilitySearchMode` bitmask constants (`native_interface_accessibility.h`).
pub const OHOS_SEARCH_PREFETCH_PREDECESSORS: i32 = 1 << 0;
pub const OHOS_SEARCH_PREFETCH_SIBLINGS: i32 = 1 << 1;
pub const OHOS_SEARCH_PREFETCH_CHILDREN: i32 = 1 << 2;
pub const OHOS_SEARCH_PREFETCH_RECURSIVE_CHILDREN: i32 = 1 << 3;
/// `ArkUI_AccessibilityFocusMoveDirection` constants (`native_interface_accessibility.h`).
pub const OHOS_DIR_UP: i32 = 0x0000_0001;
pub const OHOS_DIR_DOWN: i32 = 0x0000_0002;
pub const OHOS_DIR_LEFT: i32 = 0x0000_0004;
pub const OHOS_DIR_RIGHT: i32 = 0x0000_0008;
pub const OHOS_DIR_FORWARD: i32 = 0x0000_0010;
pub const OHOS_DIR_BACKWARD: i32 = 0x0000_0020;

/// Translate either a canonical [`OpA11yActionKind`] integer (`0..=6`) or an
/// official ArkUI `ArkUI_Accessibility_ActionType` bitmask into
/// [`OpA11yActionKind`].
pub fn translate_ohos_action_type(action_type: i32) -> Option<OpA11yActionKind> {
    if let Ok(canonical) = OpA11yActionKind::try_from(action_type) {
        return Some(canonical);
    }
    match action_type {
        OHOS_ACTION_ACCESSIBILITY_FOCUS => Some(OpA11yActionKind::Focus),
        OHOS_ACTION_CLICK | OHOS_ACTION_LONG_CLICK => Some(OpA11yActionKind::Click),
        OHOS_ACTION_SCROLL_FORWARD => Some(OpA11yActionKind::Increment),
        OHOS_ACTION_SCROLL_BACKWARD => Some(OpA11yActionKind::Decrement),
        OHOS_ACTION_SET_TEXT => Some(OpA11yActionKind::SetValue),
        OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS => Some(OpA11yActionKind::Dismiss),
        _ => None,
    }
}

#[derive(Default)]
struct BridgeSlot {
    bridge: OhosA11yBridge,
    schema_ids: HashMap<i64, String>,
    ordered_ids: Vec<i64>,
    focused_id: Option<i64>,
}

fn bridges() -> &'static Mutex<HashMap<String, BridgeSlot>> {
    static BRIDGES: OnceLock<Mutex<HashMap<String, BridgeSlot>>> = OnceLock::new();
    BRIDGES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn active_surface_id() -> &'static Mutex<String> {
    static ACTIVE_ID: OnceLock<Mutex<String>> = OnceLock::new();
    ACTIVE_ID.get_or_init(|| Mutex::new(String::new()))
}

fn lock_bridges() -> std::sync::MutexGuard<'static, HashMap<String, BridgeSlot>> {
    bridges().lock().unwrap_or_else(|p| p.into_inner())
}

/// Return the most recently attached XComponent surface id.
pub fn current_surface_id() -> String {
    active_surface_id()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

/// Bind or update the [`OhosA11yBridge`] tracked for XComponent `id` using the
/// validated `OHNativeWindow*` metrics.
///
/// # Safety
///
/// `window` must be a valid non-null `OHNativeWindow*` (never dereferenced by
/// this registration call).
pub unsafe fn attach_surface_a11y(
    id: &str,
    window: *mut c_void,
    width: u64,
    height: u64,
    dpr: f32,
) -> Result<(), PlatformError> {
    let size = PhysicalSize::new(
        (width.clamp(1, u32::MAX as u64)) as u32,
        (height.clamp(1, u32::MAX as u64)) as u32,
    );
    // SAFETY: `OhosSurfaceBridge::from_native_window` validates non-null without dereferencing.
    let surface = unsafe { OhosSurfaceBridge::from_native_window(window, size, dpr.max(0.25)) }?;
    let mut table = lock_bridges();
    if let Some(existing) = table.get_mut(id) {
        existing.bridge.set_surface_metrics(surface.metrics());
    } else {
        table.insert(
            id.to_owned(),
            BridgeSlot {
                bridge: surface.create_a11y_bridge(),
                ..BridgeSlot::default()
            },
        );
    }
    *active_surface_id()
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = id.to_owned();
    Ok(())
}

/// Remove the [`OhosA11yBridge`] (and any registered NDK provider pointer)
/// tracked for XComponent `id` on surface destroy.
pub fn detach_surface_a11y(id: &str) {
    lock_bridges().remove(id);
    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    crate::ohos_a11y_ndk::unregister_provider(id);
}

/// Apply an [`accesskit::TreeUpdate`] to the bridge for XComponent `id` and
/// flush any queued async ArkUI accessibility events on OHOS.
pub fn apply_tree_update(id: &str, update: &TreeUpdate) -> bool {
    let mut table = lock_bridges();
    let Some(slot) = table.get_mut(id) else {
        return false;
    };
    slot.bridge.apply_tree_update(update);
    slot.ordered_ids = update.nodes.iter().map(|(nid, _)| nid.0 as i64).collect();
    slot.focused_id = Some(update.focus.0 as i64);
    drop(table);
    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    crate::ohos_a11y_ndk::flush_async_events(id);
    true
}

/// Record the mapping from OHOS `element_id` to `.op` schema node id so native
/// ArkUI action callbacks can target the live engine session directly.
pub fn set_schema_id_map(id: &str, map: HashMap<i64, String>) {
    let mut table = lock_bridges();
    if let Some(slot) = table.get_mut(id) {
        slot.schema_ids = map;
    }
}

/// Resolve the `.op` schema node id for an OHOS `element_id`.
pub fn schema_id_for_element(id: &str, element_id: i64) -> Option<String> {
    lock_bridges()
        .get(id)
        .and_then(|slot| slot.schema_ids.get(&element_id).cloned())
}

/// Queue a non-blocking live-region announcement for XComponent `id`.
pub fn announce(id: &str, politeness: LivePoliteness, message: impl Into<String>) -> bool {
    let mut table = lock_bridges();
    let Some(slot) = table.get_mut(id) else {
        return false;
    };
    let queued = slot.bridge.announce(politeness, message);
    drop(table);
    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    if queued {
        crate::ohos_a11y_ndk::flush_async_events(id);
    }
    queued
}

/// Drain pending async ArkUI accessibility events for XComponent `id`.
pub fn drain_async_events(id: &str) -> Vec<OhosA11yAsyncEvent> {
    let mut table = lock_bridges();
    table
        .get_mut(id)
        .map(|slot| slot.bridge.drain_async_events())
        .unwrap_or_default()
}

/// Query a materialized ArkUI accessibility element by id (`-1` for root).
pub fn find_by_id(id: &str, element_id: i64) -> Option<OhosA11yElementInfo> {
    lock_bridges()
        .get(id)
        .and_then(|slot| slot.bridge.find_by_id(element_id).cloned())
}

/// Collect ArkUI elements for `findAccessibilityNodeInfosById` honoring
/// `ArkUI_AccessibilitySearchMode` prefetch flags.
pub fn collect_elements_for_mode(id: &str, element_id: i64, mode: i32) -> Vec<OhosA11yElementInfo> {
    let table = lock_bridges();
    let Some(slot) = table.get(id) else {
        return Vec::new();
    };
    let Some(target) = slot.bridge.find_by_id(element_id).cloned() else {
        return Vec::new();
    };
    let mut out = vec![target.clone()];
    if (mode & OHOS_SEARCH_PREFETCH_PREDECESSORS) != 0 && target.parent_id >= 0 {
        if let Some(parent) = slot.bridge.find_by_id(target.parent_id) {
            out.push(parent.clone());
        }
    }
    if (mode & OHOS_SEARCH_PREFETCH_SIBLINGS) != 0 && target.parent_id >= 0 {
        if let Some(parent) = slot.bridge.find_by_id(target.parent_id) {
            for &sib_id in &parent.child_ids {
                if sib_id != target.element_id {
                    if let Some(sib) = slot.bridge.find_by_id(sib_id) {
                        out.push(sib.clone());
                    }
                }
            }
        }
    }
    if (mode & OHOS_SEARCH_PREFETCH_RECURSIVE_CHILDREN) != 0 {
        let mut stack: Vec<i64> = target.child_ids.iter().rev().copied().collect();
        while let Some(cid) = stack.pop() {
            if let Some(child) = slot.bridge.find_by_id(cid) {
                for &grand in child.child_ids.iter().rev() {
                    stack.push(grand);
                }
                out.push(child.clone());
            }
        }
    } else if (mode & OHOS_SEARCH_PREFETCH_CHILDREN) != 0 {
        for &cid in &target.child_ids {
            if let Some(child) = slot.bridge.find_by_id(cid) {
                out.push(child.clone());
            }
        }
    }
    out
}

/// Search elements under `element_id` whose content or accessibility text
/// contains `needle` (case-insensitive).
pub fn find_elements_by_text(id: &str, element_id: i64, needle: &str) -> Vec<OhosA11yElementInfo> {
    let query = needle.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let subtree =
        collect_elements_for_mode(id, element_id, OHOS_SEARCH_PREFETCH_RECURSIVE_CHILDREN);
    subtree
        .into_iter()
        .filter(|el| {
            el.content.to_lowercase().contains(&query)
                || el.accessibility_text.to_lowercase().contains(&query)
        })
        .collect()
}

/// Return the currently focused ArkUI element for XComponent `id`.
pub fn find_focused_element(id: &str) -> Option<OhosA11yElementInfo> {
    let table = lock_bridges();
    let slot = table.get(id)?;
    let focused = slot.focused_id.unwrap_or(-1);
    slot.bridge
        .find_by_id(focused)
        .or_else(|| slot.bridge.find_by_id(-1))
        .cloned()
}

/// Return the next or previous focusable ArkUI element relative to `element_id`
/// for `findNextFocusAccessibilityNode`.
pub fn find_next_focus_element(
    id: &str,
    element_id: i64,
    direction: i32,
) -> Option<OhosA11yElementInfo> {
    let table = lock_bridges();
    let slot = table.get(id)?;
    let focusable: Vec<OhosA11yElementInfo> = slot
        .ordered_ids
        .iter()
        .filter_map(|&nid| slot.bridge.find_by_id(nid).cloned())
        .filter(|el| el.focusable && el.enabled)
        .collect();
    if focusable.is_empty() {
        return None;
    }
    let backward = matches!(direction, OHOS_DIR_BACKWARD | OHOS_DIR_UP | OHOS_DIR_LEFT);
    let forward = matches!(direction, OHOS_DIR_FORWARD | OHOS_DIR_DOWN | OHOS_DIR_RIGHT);
    if !backward && !forward {
        return None;
    }
    let pos = focusable.iter().position(|el| el.element_id == element_id);
    let next_idx = match (pos, backward) {
        (Some(idx), false) => (idx + 1) % focusable.len(),
        (Some(0), true) => focusable.len() - 1,
        (Some(idx), true) => idx - 1,
        (None, false) => 0,
        (None, true) => focusable.len() - 1,
    };
    focusable.get(next_idx).cloned()
}

/// Register the real NDK `ArkUI_AccessibilityProvider` callback table on a live
/// `OH_NativeXComponent*` during `xcomponent::adopt`.
///
/// # Safety
///
/// `component` must be the live `OH_NativeXComponent*` pointer injected by ArkUI.
#[cfg(all(target_os = "linux", target_env = "ohos"))]
pub unsafe fn register_provider_on_xcomponent(
    id: &str,
    component: *mut crate::xcomponent::OhNativeXComponent,
) -> Result<(), PlatformError> {
    {
        let mut table = lock_bridges();
        table.entry(id.to_owned()).or_default();
        *active_surface_id()
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = id.to_owned();
    }
    // SAFETY: `component` is the live `OH_NativeXComponent*` handed to `adopt`.
    unsafe { crate::ohos_a11y_ndk::register_provider_on_xcomponent(id, component) }
}

#[cfg(test)]
mod tests {
    use jian_a11y::accesskit::{Action, Node, NodeId, Rect, Role, Tree, TreeId, TreeUpdate};
    use jian_a11y::OhosA11yEventKind;

    use super::*;

    fn sample_tree() -> TreeUpdate {
        let root_id = NodeId(1);
        let btn_id = NodeId(2);
        let text_id = NodeId(3);
        let mut root = Node::new(Role::Window);
        root.set_label("OpenPencil OHOS");
        root.set_children(vec![btn_id, text_id]);
        let mut btn = Node::new(Role::Button);
        btn.set_label("Export");
        btn.add_action(Action::Click);
        btn.add_action(Action::Focus);
        btn.set_bounds(Rect {
            x0: 10.0,
            y0: 10.0,
            x1: 110.0,
            y1: 58.0,
        });
        let mut txt = Node::new(Role::TextInput);
        txt.set_label("Document Title");
        txt.add_action(Action::Focus);
        txt.add_action(Action::SetValue);
        txt.set_bounds(Rect {
            x0: 10.0,
            y0: 70.0,
            x1: 240.0,
            y1: 114.0,
        });
        TreeUpdate {
            nodes: vec![(root_id, root), (btn_id, btn), (text_id, txt)],
            tree: Some(Tree::new(root_id)),
            tree_id: TreeId::ROOT,
            focus: btn_id,
        }
    }

    #[test]
    fn ohos_a11y_lifecycle_attaches_queries_traverses_and_detaches() {
        let id = "openpencil_surface_test";
        let mut sentinel = 0x1234_usize;
        let ptr = (&mut sentinel as *mut usize).cast::<c_void>();
        // SAFETY: `sentinel` stays alive for the test and is never dereferenced.
        unsafe { attach_surface_a11y(id, ptr, 1260, 2720, 3.0) }.expect("attach a11y bridge");

        let update = sample_tree();
        assert!(apply_tree_update(id, &update));
        set_schema_id_map(
            id,
            HashMap::from([(2, "btn_export".to_owned()), (3, "title_input".to_owned())]),
        );
        assert_eq!(schema_id_for_element(id, 2).as_deref(), Some("btn_export"));

        let root_el = find_by_id(id, -1).expect("root element");
        assert_eq!(root_el.component_type, "root");
        assert_eq!(root_el.child_ids, vec![2, 3]);

        let recursive = collect_elements_for_mode(id, -1, OHOS_SEARCH_PREFETCH_RECURSIVE_CHILDREN);
        assert_eq!(recursive.len(), 3);

        let matched = find_elements_by_text(id, -1, "title");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].element_id, 3);

        let focused = find_focused_element(id).expect("focused");
        assert_eq!(focused.element_id, 2);
        let next = find_next_focus_element(id, 2, OHOS_DIR_FORWARD).expect("next focus");
        assert_eq!(next.element_id, 3);
        let prev = find_next_focus_element(id, 3, OHOS_DIR_BACKWARD).expect("prev focus");
        assert_eq!(prev.element_id, 2);

        assert!(announce(id, LivePoliteness::Polite, "Saved"));
        let events = drain_async_events(id);
        assert!(events
            .iter()
            .any(|e| e.kind == OhosA11yEventKind::PageStateUpdate));
        assert!(events
            .iter()
            .any(|e| e.kind == OhosA11yEventKind::AnnounceForAccessibility));

        detach_surface_a11y(id);
        assert!(find_by_id(id, -1).is_none());
    }

    #[test]
    fn ohos_action_type_translation_uses_official_ndk_bitmasks() {
        assert_eq!(
            translate_ohos_action_type(OpA11yActionKind::Focus as i32),
            Some(OpA11yActionKind::Focus)
        );
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_CLICK),
            Some(OpA11yActionKind::Click)
        );
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_ACCESSIBILITY_FOCUS),
            Some(OpA11yActionKind::Focus)
        );
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS),
            Some(OpA11yActionKind::Dismiss)
        );
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_SCROLL_FORWARD),
            Some(OpA11yActionKind::Increment)
        );
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_SCROLL_BACKWARD),
            Some(OpA11yActionKind::Decrement)
        );
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_SET_TEXT),
            Some(OpA11yActionKind::SetValue)
        );
    }
}
