//! HarmonyOS NEXT (`ArkUI_AccessibilityProvider`) lifecycle bridge for
//! `op-engine-napi`, backed by `jian-platform::OhosA11yBridge` and `jian-a11y`.
//!
//! Host-testable on all targets; raw `OH_NativeXComponent` registration is
//! target-gated to `#[cfg(all(target_os = "linux", target_env = "ohos"))]`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

use jian_a11y::accesskit::TreeUpdate;
use jian_a11y::{LivePoliteness, OhosA11yAsyncEvent, OhosA11yElementInfo};
use jian_platform::{OhosA11yBridge, OhosSurfaceBridge, PhysicalSize, PlatformError};
use op_engine_ffi::OpA11yActionKind;

/// ArkUI NDK `ArkUI_Accessibility_ActionType` bitmask constants
/// (`native_interface_accessibility.h`).
pub const OHOS_ACTION_CLICK: i32 = 1 << 0;
pub const OHOS_ACTION_ACCESSIBILITY_FOCUS: i32 = 1 << 2;
pub const OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS: i32 = 1 << 3;
pub const OHOS_ACTION_SCROLL_FORWARD: i32 = 1 << 4;
pub const OHOS_ACTION_SCROLL_BACKWARD: i32 = 1 << 5;
pub const OHOS_ACTION_SET_TEXT: i32 = 1 << 10;
pub const OHOS_ACTION_SHOW_ON_SCREEN: i32 = 1 << 11;

/// Translate either a canonical [`OpA11yActionKind`] integer (`0..=6`) or an
/// ArkUI `ArkUI_Accessibility_ActionType` bitmask into [`OpA11yActionKind`].
pub fn translate_ohos_action_type(action_type: i32) -> Option<OpA11yActionKind> {
    if let Ok(canonical) = OpA11yActionKind::try_from(action_type) {
        return Some(canonical);
    }
    match action_type {
        OHOS_ACTION_ACCESSIBILITY_FOCUS => Some(OpA11yActionKind::Focus),
        OHOS_ACTION_CLICK => Some(OpA11yActionKind::Click),
        OHOS_ACTION_SCROLL_FORWARD => Some(OpA11yActionKind::Increment),
        OHOS_ACTION_SCROLL_BACKWARD => Some(OpA11yActionKind::Decrement),
        OHOS_ACTION_SET_TEXT => Some(OpA11yActionKind::SetValue),
        OHOS_ACTION_SHOW_ON_SCREEN => Some(OpA11yActionKind::ScrollIntoView),
        OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS => Some(OpA11yActionKind::Dismiss),
        _ => None,
    }
}

fn bridges() -> &'static Mutex<HashMap<String, OhosA11yBridge>> {
    static BRIDGES: OnceLock<Mutex<HashMap<String, OhosA11yBridge>>> = OnceLock::new();
    BRIDGES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_bridges() -> std::sync::MutexGuard<'static, HashMap<String, OhosA11yBridge>> {
    bridges().lock().unwrap_or_else(|p| p.into_inner())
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
        existing.set_surface_metrics(surface.metrics());
    } else {
        table.insert(id.to_owned(), surface.create_a11y_bridge());
    }
    Ok(())
}

/// Remove the [`OhosA11yBridge`] tracked for XComponent `id` on surface destroy.
pub fn detach_surface_a11y(id: &str) {
    lock_bridges().remove(id);
}

/// Apply an [`accesskit::TreeUpdate`] to the bridge for XComponent `id`.
pub fn apply_tree_update(id: &str, update: &TreeUpdate) -> bool {
    let mut table = lock_bridges();
    let Some(bridge) = table.get_mut(id) else {
        return false;
    };
    bridge.apply_tree_update(update);
    true
}

/// Queue a non-blocking live-region announcement for XComponent `id`.
pub fn announce(id: &str, politeness: LivePoliteness, message: impl Into<String>) -> bool {
    let mut table = lock_bridges();
    let Some(bridge) = table.get_mut(id) else {
        return false;
    };
    bridge.announce(politeness, message)
}

/// Drain pending async ArkUI accessibility events for XComponent `id`.
pub fn drain_async_events(id: &str) -> Vec<OhosA11yAsyncEvent> {
    let mut table = lock_bridges();
    table
        .get_mut(id)
        .map(OhosA11yBridge::drain_async_events)
        .unwrap_or_default()
}

/// Query a materialized ArkUI accessibility element by id (`-1` for root).
pub fn find_by_id(id: &str, element_id: i64) -> Option<OhosA11yElementInfo> {
    lock_bridges()
        .get(id)
        .and_then(|bridge| bridge.find_by_id(element_id).cloned())
}

/// Register the NDK `ArkUI_AccessibilityProvider` callback table on a live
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
    let mut table = lock_bridges();
    let bridge = table.entry(id.to_owned()).or_default();
    let ohos_comp = component.cast::<jian_platform::ohos::OhNativeXComponent>();
    // SAFETY: `OhNativeXComponent` is an identical opaque `#[repr(C)]` wrapper.
    unsafe {
        bridge.register_on_xcomponent(ohos_comp)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use jian_a11y::accesskit::{Action, Node, NodeId, Rect, Role, Tree, TreeId, TreeUpdate};
    use jian_a11y::OhosA11yEventKind;

    use super::*;

    #[test]
    fn ohos_a11y_lifecycle_attaches_projects_announces_and_detaches() {
        let id = "openpencil_surface_test";
        let mut sentinel = 0x1234_usize;
        let ptr = (&mut sentinel as *mut usize).cast::<c_void>();
        // SAFETY: `sentinel` stays alive for the test and is never dereferenced.
        unsafe { attach_surface_a11y(id, ptr, 1260, 2720, 3.0) }.expect("attach a11y bridge");

        let root_id = NodeId(1);
        let btn_id = NodeId(2);
        let mut root = Node::new(Role::Window);
        root.set_label("OpenPencil OHOS");
        root.set_children(vec![btn_id]);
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
        let update = TreeUpdate {
            nodes: vec![(root_id, root), (btn_id, btn)],
            tree: Some(Tree::new(root_id)),
            tree_id: TreeId::ROOT,
            focus: btn_id,
        };

        assert!(apply_tree_update(id, &update));
        let root_el = find_by_id(id, -1).expect("root element");
        assert_eq!(root_el.component_type, "root");
        assert_eq!(root_el.child_ids, vec![2]);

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
    fn ohos_action_type_translation_covers_all_seven_intents() {
        assert_eq!(
            translate_ohos_action_type(OpA11yActionKind::Focus as i32),
            Some(OpA11yActionKind::Focus)
        );
        assert_eq!(
            translate_ohos_action_type(OpA11yActionKind::Click as i32),
            Some(OpA11yActionKind::Click)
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
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_SHOW_ON_SCREEN),
            Some(OpA11yActionKind::ScrollIntoView)
        );
        assert_eq!(
            translate_ohos_action_type(OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS),
            Some(OpA11yActionKind::Dismiss)
        );
    }
}
