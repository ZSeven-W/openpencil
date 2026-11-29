//! Live OpenHarmony `libace_ndk.z.so` Accessibility Provider FFI bindings
//! (`OH_NativeXComponent_GetNativeAccessibilityProvider`,
//! `OH_ArkUI_AccessibilityProviderRegisterCallback`,
//! `OH_ArkUI_SendAccessibilityAsyncEvent`) transcribed verbatim from
//! `<arkui/native_interface_accessibility.h>` (API 13+).

#![cfg(all(target_os = "linux", target_env = "ohos"))]

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::{Mutex, OnceLock};

use jian_a11y::{OhosA11yElementInfo, OhosA11yEventKind};
use jian_platform::PlatformError;

use crate::ohos_a11y::{
    collect_elements_for_mode, current_surface_id, drain_async_events, find_elements_by_text,
    find_focused_element, find_next_focus_element, schema_id_for_element,
    translate_ohos_action_type, OHOS_ACTION_ACCESSIBILITY_FOCUS,
    OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS, OHOS_ACTION_CLICK, OHOS_ACTION_SET_TEXT,
};
use crate::xcomponent::OhNativeXComponent;

const RESULT_OK: i32 = 0;
const RESULT_FAILED: i32 = -1;
const RESULT_BAD_PARAM: i32 = -2;

const NDK_EVENT_TEXT_UPDATE: i32 = 0x0000_0010;
const NDK_EVENT_PAGE_STATE_UPDATE: i32 = 0x0000_0020;
const NDK_EVENT_ACCESSIBILITY_FOCUSED: i32 = 0x0000_8000;
const NDK_EVENT_REQUEST_ACCESSIBILITY_FOCUS: i32 = 0x0200_0000;
const NDK_EVENT_ANNOUNCE_FOR_ACCESSIBILITY: i32 = 0x1000_0000;

#[repr(C)]
pub struct ArkUiAccessibilityProvider {
    _private: [u8; 0],
}

#[repr(C)]
pub struct ArkUiAccessibilityElementInfo {
    _private: [u8; 0],
}

#[repr(C)]
pub struct ArkUiAccessibilityElementInfoList {
    _private: [u8; 0],
}

#[repr(C)]
pub struct ArkUiAccessibilityEventInfo {
    _private: [u8; 0],
}

#[repr(C)]
pub struct ArkUiAccessibilityActionArguments {
    _private: [u8; 0],
}

#[repr(C)]
struct ArkUiAccessibleAction {
    action_type: i32,
    description: *const c_char,
}

#[repr(C)]
struct ArkUiAccessibleRect {
    left_top_x: i32,
    left_top_y: i32,
    right_bottom_x: i32,
    right_bottom_y: i32,
}

#[repr(C)]
struct ArkUiAccessibilityProviderCallbacks {
    find_accessibility_node_infos_by_id: Option<
        unsafe extern "C" fn(
            element_id: i64,
            mode: i32,
            request_id: i32,
            element_list: *mut ArkUiAccessibilityElementInfoList,
        ) -> i32,
    >,
    find_accessibility_node_infos_by_text: Option<
        unsafe extern "C" fn(
            element_id: i64,
            text: *const c_char,
            request_id: i32,
            element_list: *mut ArkUiAccessibilityElementInfoList,
        ) -> i32,
    >,
    find_focused_accessibility_node: Option<
        unsafe extern "C" fn(
            element_id: i64,
            focus_type: i32,
            request_id: i32,
            element_info: *mut ArkUiAccessibilityElementInfo,
        ) -> i32,
    >,
    find_next_focus_accessibility_node: Option<
        unsafe extern "C" fn(
            element_id: i64,
            direction: i32,
            request_id: i32,
            element_info: *mut ArkUiAccessibilityElementInfo,
        ) -> i32,
    >,
    execute_accessibility_action: Option<
        unsafe extern "C" fn(
            element_id: i64,
            action: i32,
            action_arguments: *mut ArkUiAccessibilityActionArguments,
            request_id: i32,
        ) -> i32,
    >,
    clear_focused_focus_accessibility_node: Option<unsafe extern "C" fn() -> i32>,
    get_accessibility_node_cursor_position:
        Option<unsafe extern "C" fn(element_id: i64, request_id: i32, index: *mut i32) -> i32>,
}

#[link(name = "ace_ndk.z")]
extern "C" {
    fn OH_NativeXComponent_GetNativeAccessibilityProvider(
        component: *mut OhNativeXComponent,
        handle: *mut *mut ArkUiAccessibilityProvider,
    ) -> i32;
    fn OH_ArkUI_AccessibilityProviderRegisterCallback(
        provider: *mut ArkUiAccessibilityProvider,
        callbacks: *mut ArkUiAccessibilityProviderCallbacks,
    ) -> i32;
    fn OH_ArkUI_SendAccessibilityAsyncEvent(
        provider: *mut ArkUiAccessibilityProvider,
        event_info: *mut ArkUiAccessibilityEventInfo,
        callback: Option<extern "C" fn(error_code: i32)>,
    );
    fn OH_ArkUI_AddAndGetAccessibilityElementInfo(
        list: *mut ArkUiAccessibilityElementInfoList,
    ) -> *mut ArkUiAccessibilityElementInfo;
    fn OH_ArkUI_CreateAccessibilityEventInfo() -> *mut ArkUiAccessibilityEventInfo;
    fn OH_ArkUI_DestoryAccessibilityEventInfo(event_info: *mut ArkUiAccessibilityEventInfo);
    fn OH_ArkUI_AccessibilityEventSetEventType(
        event_info: *mut ArkUiAccessibilityEventInfo,
        event_type: i32,
    ) -> i32;
    fn OH_ArkUI_AccessibilityEventSetTextAnnouncedForAccessibility(
        event_info: *mut ArkUiAccessibilityEventInfo,
        text: *const c_char,
    ) -> i32;
    fn OH_ArkUI_AccessibilityEventSetRequestFocusId(
        event_info: *mut ArkUiAccessibilityEventInfo,
        request_focus_id: i32,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetElementId(
        info: *mut ArkUiAccessibilityElementInfo,
        element_id: i32,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetParentId(
        info: *mut ArkUiAccessibilityElementInfo,
        parent_id: i32,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetComponentType(
        info: *mut ArkUiAccessibilityElementInfo,
        component_type: *const c_char,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetContents(
        info: *mut ArkUiAccessibilityElementInfo,
        contents: *const c_char,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetAccessibilityText(
        info: *mut ArkUiAccessibilityElementInfo,
        text: *const c_char,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetChildNodeIds(
        info: *mut ArkUiAccessibilityElementInfo,
        child_count: i32,
        child_node_ids: *mut i64,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetOperationActions(
        info: *mut ArkUiAccessibilityElementInfo,
        operation_count: i32,
        operation_actions: *mut ArkUiAccessibleAction,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetScreenRect(
        info: *mut ArkUiAccessibilityElementInfo,
        screen_rect: *mut ArkUiAccessibleRect,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetFocusable(
        info: *mut ArkUiAccessibilityElementInfo,
        focusable: bool,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetFocused(
        info: *mut ArkUiAccessibilityElementInfo,
        focused: bool,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetVisible(
        info: *mut ArkUiAccessibilityElementInfo,
        visible: bool,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetAccessibilityFocused(
        info: *mut ArkUiAccessibilityElementInfo,
        focused: bool,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetClickable(
        info: *mut ArkUiAccessibilityElementInfo,
        clickable: bool,
    ) -> i32;
    fn OH_ArkUI_AccessibilityElementInfoSetEnabled(
        info: *mut ArkUiAccessibilityElementInfo,
        enabled: bool,
    ) -> i32;
    fn OH_ArkUI_FindAccessibilityActionArgumentByKey(
        arguments: *mut ArkUiAccessibilityActionArguments,
        key: *const c_char,
        value: *mut *mut c_char,
    ) -> i32;
}

/// Live `ArkUI_AccessibilityProvider*` handles indexed by XComponent surface id.
fn providers() -> &'static Mutex<HashMap<String, usize>> {
    static PROVIDERS: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    PROVIDERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Static callback table borrowed by ArkUI for the XComponent's lifetime.
static mut NDK_CALLBACKS: ArkUiAccessibilityProviderCallbacks =
    ArkUiAccessibilityProviderCallbacks {
        find_accessibility_node_infos_by_id: Some(cb_find_by_id),
        find_accessibility_node_infos_by_text: Some(cb_find_by_text),
        find_focused_accessibility_node: Some(cb_find_focused),
        find_next_focus_accessibility_node: Some(cb_find_next_focus),
        execute_accessibility_action: Some(cb_execute_action),
        clear_focused_focus_accessibility_node: Some(cb_clear_focused),
        get_accessibility_node_cursor_position: Some(cb_get_cursor_position),
    };

/// Acquire the native `ArkUI_AccessibilityProvider*` from `component` and
/// register our live callback table on `libace_ndk.z.so`.
///
/// # Safety
///
/// `component` must be the live `OH_NativeXComponent*` pointer injected by ArkUI.
pub unsafe fn register_provider_on_xcomponent(
    id: &str,
    component: *mut OhNativeXComponent,
) -> Result<(), PlatformError> {
    if component.is_null() {
        return Err(PlatformError::NullNativeWindow);
    }
    let mut provider: *mut ArkUiAccessibilityProvider = std::ptr::null_mut();
    // SAFETY: `component` is live for the duration of `xcomponent::adopt`.
    let get_rc =
        unsafe { OH_NativeXComponent_GetNativeAccessibilityProvider(component, &mut provider) };
    if get_rc != RESULT_OK || provider.is_null() {
        return Err(PlatformError::OhosNdk {
            op: "OH_NativeXComponent_GetNativeAccessibilityProvider",
            code: get_rc,
        });
    }
    let cb_ptr = &raw mut NDK_CALLBACKS;
    // SAFETY: `provider` is live and `NDK_CALLBACKS` has `'static` lifetime.
    let reg_rc = unsafe { OH_ArkUI_AccessibilityProviderRegisterCallback(provider, cb_ptr) };
    if reg_rc != RESULT_OK {
        return Err(PlatformError::OhosNdk {
            op: "OH_ArkUI_AccessibilityProviderRegisterCallback",
            code: reg_rc,
        });
    }
    providers()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(id.to_owned(), provider as usize);
    crate::hilog::info(
        "OpNapi",
        &format!("ArkUI AccessibilityProvider registered for {id}"),
    );
    Ok(())
}

/// Drop the cached provider handle when the XComponent surface is destroyed.
pub fn unregister_provider(id: &str) {
    providers()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(id);
}

extern "C" fn on_async_event_sent(error_code: i32) {
    if error_code != RESULT_OK {
        crate::hilog::error(
            "OpNapi",
            &format!("OH_ArkUI_SendAccessibilityAsyncEvent error ({error_code})"),
        );
    }
}

/// Flush all queued [`OhosA11yAsyncEvent`]s for `id` over
/// `OH_ArkUI_SendAccessibilityAsyncEvent`.
pub fn flush_async_events(id: &str) {
    let provider_raw = providers()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(id)
        .copied()
        .unwrap_or(0);
    if provider_raw == 0 {
        return;
    }
    let provider = provider_raw as *mut ArkUiAccessibilityProvider;
    for event in drain_async_events(id) {
        // SAFETY: `event_info` is created and destroyed within this loop iteration.
        unsafe {
            let event_info = OH_ArkUI_CreateAccessibilityEventInfo();
            if event_info.is_null() {
                continue;
            }
            let ndk_type = match event.kind {
                OhosA11yEventKind::Focus => NDK_EVENT_ACCESSIBILITY_FOCUSED,
                OhosA11yEventKind::TextChanged => NDK_EVENT_TEXT_UPDATE,
                OhosA11yEventKind::PageStateUpdate => NDK_EVENT_PAGE_STATE_UPDATE,
                OhosA11yEventKind::AnnounceForAccessibility => NDK_EVENT_ANNOUNCE_FOR_ACCESSIBILITY,
                OhosA11yEventKind::RequestFocus => NDK_EVENT_REQUEST_ACCESSIBILITY_FOCUS,
            };
            let _ = OH_ArkUI_AccessibilityEventSetEventType(event_info, ndk_type);
            let _ =
                OH_ArkUI_AccessibilityEventSetRequestFocusId(event_info, event.element_id as i32);
            if let Some(msg) = event.text_announce {
                if let Ok(cmsg) = CString::new(msg) {
                    let _ = OH_ArkUI_AccessibilityEventSetTextAnnouncedForAccessibility(
                        event_info,
                        cmsg.as_ptr(),
                    );
                }
            }
            OH_ArkUI_SendAccessibilityAsyncEvent(provider, event_info, Some(on_async_event_sent));
            OH_ArkUI_DestoryAccessibilityEventInfo(event_info);
        }
    }
}

/// Populate a single NDK `ArkUI_AccessibilityElementInfo` from our snapshot.
unsafe fn populate_element_info(
    dst: *mut ArkUiAccessibilityElementInfo,
    src: &OhosA11yElementInfo,
) {
    if dst.is_null() {
        return;
    }
    unsafe {
        let _ = OH_ArkUI_AccessibilityElementInfoSetElementId(dst, src.element_id as i32);
        let _ = OH_ArkUI_AccessibilityElementInfoSetParentId(dst, src.parent_id as i32);
        if let Ok(ctype) = CString::new(src.component_type) {
            let _ = OH_ArkUI_AccessibilityElementInfoSetComponentType(dst, ctype.as_ptr());
        }
        if let Ok(content) = CString::new(src.content.as_str()) {
            let _ = OH_ArkUI_AccessibilityElementInfoSetContents(dst, content.as_ptr());
        }
        if let Ok(text) = CString::new(src.accessibility_text.as_str()) {
            let _ = OH_ArkUI_AccessibilityElementInfoSetAccessibilityText(dst, text.as_ptr());
        }
        let mut rect = ArkUiAccessibleRect {
            left_top_x: src.screen_rect.x0.round() as i32,
            left_top_y: src.screen_rect.y0.round() as i32,
            right_bottom_x: src.screen_rect.x1.round() as i32,
            right_bottom_y: src.screen_rect.y1.round() as i32,
        };
        let _ = OH_ArkUI_AccessibilityElementInfoSetScreenRect(dst, &mut rect);
        let _ = OH_ArkUI_AccessibilityElementInfoSetEnabled(dst, src.enabled);
        let _ = OH_ArkUI_AccessibilityElementInfoSetFocusable(dst, src.focusable);
        let _ = OH_ArkUI_AccessibilityElementInfoSetFocused(dst, src.focused);
        let _ = OH_ArkUI_AccessibilityElementInfoSetAccessibilityFocused(dst, src.focused);
        let _ = OH_ArkUI_AccessibilityElementInfoSetClickable(dst, src.clickable);
        let _ = OH_ArkUI_AccessibilityElementInfoSetVisible(dst, true);
        if !src.child_ids.is_empty() {
            let mut kids = src.child_ids.clone();
            let _ = OH_ArkUI_AccessibilityElementInfoSetChildNodeIds(
                dst,
                kids.len() as i32,
                kids.as_mut_ptr(),
            );
        }
        let mut actions = Vec::new();
        if src.focusable {
            actions.push(ArkUiAccessibleAction {
                action_type: OHOS_ACTION_ACCESSIBILITY_FOCUS,
                description: c"focus".as_ptr(),
            });
            actions.push(ArkUiAccessibleAction {
                action_type: OHOS_ACTION_CLEAR_ACCESSIBILITY_FOCUS,
                description: c"clear_focus".as_ptr(),
            });
        }
        if src.clickable {
            actions.push(ArkUiAccessibleAction {
                action_type: OHOS_ACTION_CLICK,
                description: c"click".as_ptr(),
            });
        }
        if !actions.is_empty() {
            let _ = OH_ArkUI_AccessibilityElementInfoSetOperationActions(
                dst,
                actions.len() as i32,
                actions.as_mut_ptr(),
            );
        }
    }
}

unsafe extern "C" fn cb_find_by_id(
    element_id: i64,
    mode: i32,
    _request_id: i32,
    element_list: *mut ArkUiAccessibilityElementInfoList,
) -> i32 {
    if element_list.is_null() {
        return RESULT_BAD_PARAM;
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let surface_id = current_surface_id();
        for el in collect_elements_for_mode(&surface_id, element_id, mode) {
            // SAFETY: `element_list` is valid for this callback invocation.
            unsafe {
                let slot = OH_ArkUI_AddAndGetAccessibilityElementInfo(element_list);
                populate_element_info(slot, &el);
            }
        }
        RESULT_OK
    }));
    res.unwrap_or(RESULT_FAILED)
}

unsafe extern "C" fn cb_find_by_text(
    element_id: i64,
    text: *const c_char,
    _request_id: i32,
    element_list: *mut ArkUiAccessibilityElementInfoList,
) -> i32 {
    if text.is_null() || element_list.is_null() {
        return RESULT_BAD_PARAM;
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `text` is a NUL-terminated UTF-8 string from ArkUI.
        let needle = unsafe { CStr::from_ptr(text) }.to_str().unwrap_or_default();
        let surface_id = current_surface_id();
        for el in find_elements_by_text(&surface_id, element_id, needle) {
            unsafe {
                let slot = OH_ArkUI_AddAndGetAccessibilityElementInfo(element_list);
                populate_element_info(slot, &el);
            }
        }
        RESULT_OK
    }));
    res.unwrap_or(RESULT_FAILED)
}

unsafe extern "C" fn cb_find_focused(
    _element_id: i64,
    _focus_type: i32,
    _request_id: i32,
    element_info: *mut ArkUiAccessibilityElementInfo,
) -> i32 {
    if element_info.is_null() {
        return RESULT_BAD_PARAM;
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let surface_id = current_surface_id();
        if let Some(el) = find_focused_element(&surface_id) {
            unsafe { populate_element_info(element_info, &el) };
        }
        RESULT_OK
    }));
    res.unwrap_or(RESULT_FAILED)
}

unsafe extern "C" fn cb_find_next_focus(
    element_id: i64,
    direction: i32,
    _request_id: i32,
    element_info: *mut ArkUiAccessibilityElementInfo,
) -> i32 {
    if element_info.is_null() {
        return RESULT_BAD_PARAM;
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let surface_id = current_surface_id();
        if let Some(el) = find_next_focus_element(&surface_id, element_id, direction) {
            unsafe { populate_element_info(element_info, &el) };
        }
        RESULT_OK
    }));
    res.unwrap_or(RESULT_FAILED)
}

unsafe extern "C" fn cb_execute_action(
    element_id: i64,
    action: i32,
    action_arguments: *mut ArkUiAccessibilityActionArguments,
    _request_id: i32,
) -> i32 {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(kind) = translate_ohos_action_type(action) else {
            return RESULT_BAD_PARAM;
        };
        let surface_id = current_surface_id();
        let engine = crate::window::engine_for(&surface_id);
        if engine == 0 {
            return RESULT_OK;
        }
        let node_id = schema_id_for_element(&surface_id, element_id)
            .unwrap_or_else(|| element_id.to_string());
        let mut value = String::new();
        if action == OHOS_ACTION_SET_TEXT && !action_arguments.is_null() {
            let mut raw_val: *mut c_char = std::ptr::null_mut();
            // SAFETY: ArkUI owns `action_arguments` for the callback lifetime.
            let ok = unsafe {
                OH_ArkUI_FindAccessibilityActionArgumentByKey(
                    action_arguments,
                    c"ACTION_ARGUEMENT_SET_TEXT".as_ptr(),
                    &mut raw_val,
                )
            };
            if ok == RESULT_OK && !raw_val.is_null() {
                value = unsafe { CStr::from_ptr(raw_val) }
                    .to_str()
                    .unwrap_or_default()
                    .to_owned();
            }
        }
        let node_bytes = node_id.into_bytes();
        let value_bytes = value.into_bytes();
        let status = crate::bindings::call_status(engine, move |e| unsafe {
            op_engine_ffi::op_a11y_perform_action(
                e,
                kind as i32,
                node_bytes.as_ptr(),
                node_bytes.len(),
                value_bytes.as_ptr(),
                value_bytes.len(),
            )
        });
        if status == 0 {
            flush_async_events(&surface_id);
            RESULT_OK
        } else {
            RESULT_FAILED
        }
    }));
    res.unwrap_or(RESULT_FAILED)
}

unsafe extern "C" fn cb_clear_focused() -> i32 {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let surface_id = current_surface_id();
        let engine = crate::window::engine_for(&surface_id);
        if engine != 0 {
            let _ = crate::bindings::call_status(engine, |e| unsafe {
                op_engine_ffi::op_a11y_perform_action(
                    e,
                    op_engine_ffi::OpA11yActionKind::Dismiss as i32,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    0,
                )
            });
            flush_async_events(&surface_id);
        }
        RESULT_OK
    }));
    res.unwrap_or(RESULT_FAILED)
}

unsafe extern "C" fn cb_get_cursor_position(
    _element_id: i64,
    _request_id: i32,
    index: *mut i32,
) -> i32 {
    if index.is_null() {
        return RESULT_BAD_PARAM;
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let surface_id = current_surface_id();
        let engine = crate::window::engine_for(&surface_id);
        let pos = if engine != 0 {
            crate::bindings::with_engine(engine, |e| unsafe {
                op_engine_jni::ime_a11y_bridge::selected_range_on_engine(e, true)
            })
            .filter(|s| s.status == op_engine_ffi::OpStatus::Ok && s.has_selection)
            .map(|s| s.end as i32)
            .unwrap_or(0)
        } else {
            0
        };
        // SAFETY: `index` is non-null and writable per NDK contract.
        unsafe {
            *index = pos;
        }
        RESULT_OK
    }));
    res.unwrap_or(RESULT_FAILED)
}
