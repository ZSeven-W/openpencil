//! Bidirectional UTF-16 `InputMethodController` (`TextInputClient`) and
//! `ArkUI_AccessibilityProvider` (`A11yActionIntent`) NAPI entry points for
//! HarmonyOS NEXT (`aarch64-unknown-linux-ohos`).

#![cfg(all(target_os = "linux", target_env = "ohos"))]

use napi_derive_ohos::napi;
use op_engine_ffi::OpStatus;
use op_engine_jni::ime_a11y_bridge::{
    focused_a11y_node_on_engine, marked_range_on_engine, selected_range_on_engine,
    text_for_range_on_engine,
};

use crate::action::STATUS_CLOSING;
use crate::bindings::{call_status, with_engine};
use crate::ohos_a11y::translate_ohos_action_type;

/// Owned result for `textForRange`.
#[napi(object)]
pub struct TextRangeResult {
    pub status: i32,
    pub text: String,
    pub adjusted_start: i32,
    pub adjusted_end: i32,
}

/// Owned result for `textSelectedRange`.
#[napi(object)]
pub struct SelectedRangeResult {
    pub status: i32,
    pub has_selection: bool,
    pub start: i32,
    pub end: i32,
    pub reversed: bool,
}

/// Owned result for `textMarkedRange`.
#[napi(object)]
pub struct MarkedRangeResult {
    pub status: i32,
    pub has_marked: bool,
    pub start: i32,
    pub end: i32,
}

#[napi(js_name = "textForRange")]
pub fn text_for_range(engine: i64, start_utf16: i32, end_utf16: i32) -> TextRangeResult {
    with_engine(engine, move |e| {
        // SAFETY: dispatched onto the engine's owner thread.
        let snap = unsafe {
            text_for_range_on_engine(e, start_utf16.max(0) as u32, end_utf16.max(0) as u32)
        };
        TextRangeResult {
            status: snap.status as i32,
            text: snap.text,
            adjusted_start: snap.adjusted_start as i32,
            adjusted_end: snap.adjusted_end as i32,
        }
    })
    .unwrap_or(TextRangeResult {
        status: STATUS_CLOSING,
        text: String::new(),
        adjusted_start: 0,
        adjusted_end: 0,
    })
}

#[napi(js_name = "textSelectedRange")]
pub fn text_selected_range(engine: i64, ignore_disabled: bool) -> SelectedRangeResult {
    with_engine(engine, move |e| {
        // SAFETY: dispatched onto the engine's owner thread.
        let snap = unsafe { selected_range_on_engine(e, ignore_disabled) };
        SelectedRangeResult {
            status: snap.status as i32,
            has_selection: snap.has_selection,
            start: snap.start as i32,
            end: snap.end as i32,
            reversed: snap.reversed,
        }
    })
    .unwrap_or(SelectedRangeResult {
        status: STATUS_CLOSING,
        has_selection: false,
        start: 0,
        end: 0,
        reversed: false,
    })
}

#[napi(js_name = "textMarkedRange")]
pub fn text_marked_range(engine: i64) -> MarkedRangeResult {
    with_engine(engine, move |e| {
        // SAFETY: dispatched onto the engine's owner thread.
        let snap = unsafe { marked_range_on_engine(e) };
        MarkedRangeResult {
            status: snap.status as i32,
            has_marked: snap.has_marked,
            start: snap.start as i32,
            end: snap.end as i32,
        }
    })
    .unwrap_or(MarkedRangeResult {
        status: STATUS_CLOSING,
        has_marked: false,
        start: 0,
        end: 0,
    })
}

#[napi(js_name = "textReplaceInRange")]
pub fn text_replace_in_range(
    engine: i64,
    has_range: bool,
    start_utf16: i32,
    end_utf16: i32,
    text: String,
) -> i32 {
    let bytes = text.into_bytes();
    // SAFETY: `bytes` outlives the call; dispatched onto the owner thread.
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_replace_in_range(
            e,
            has_range,
            start_utf16.max(0) as u32,
            end_utf16.max(0) as u32,
            bytes.as_ptr(),
            bytes.len(),
        )
    })
}

#[napi(js_name = "textDeleteSurrounding")]
pub fn text_delete_surrounding(engine: i64, before_utf16: i32, after_utf16: i32) -> i32 {
    // SAFETY: dispatched onto the engine's owner thread.
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_delete_surrounding(
            e,
            before_utf16.max(0) as u32,
            after_utf16.max(0) as u32,
        )
    })
}

#[napi(js_name = "textReplaceAndMark")]
#[allow(clippy::too_many_arguments)]
pub fn text_replace_and_mark(
    engine: i64,
    has_range: bool,
    start_utf16: i32,
    end_utf16: i32,
    text: String,
    has_new_selection: bool,
    new_sel_start: i32,
    new_sel_end: i32,
) -> i32 {
    let bytes = text.into_bytes();
    // SAFETY: `bytes` outlives the call; dispatched onto the owner thread.
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_replace_and_mark(
            e,
            has_range,
            start_utf16.max(0) as u32,
            end_utf16.max(0) as u32,
            bytes.as_ptr(),
            bytes.len(),
            has_new_selection,
            new_sel_start.max(0) as u32,
            new_sel_end.max(0) as u32,
        )
    })
}

#[napi(js_name = "textSetComposingRegion")]
pub fn text_set_composing_region(engine: i64, start_utf16: i32, end_utf16: i32) -> i32 {
    // SAFETY: dispatched onto the engine's owner thread.
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_set_composing_region(
            e,
            start_utf16.max(0) as u32,
            end_utf16.max(0) as u32,
        )
    })
}

#[napi(js_name = "textBoundsForRange")]
pub fn text_bounds_for_range(engine: i64, start_utf16: i32, end_utf16: i32) -> Vec<f64> {
    with_engine(engine, move |e| {
        let mut rect = [0.0f32; 4];
        // SAFETY: `rect` covers 4 writable floats on the owner thread.
        let status = unsafe {
            op_engine_ffi::op_text_bounds_for_range(
                e,
                start_utf16.max(0) as u32,
                end_utf16.max(0) as u32,
                rect.as_mut_ptr(),
            )
        };
        if status == OpStatus::Ok {
            rect.iter().map(|v| *v as f64).collect()
        } else {
            Vec::new()
        }
    })
    .unwrap_or_default()
}

#[napi(js_name = "a11yDispatchAction")]
pub fn a11y_dispatch_action(
    engine: i64,
    action_type: i32,
    node_id: String,
    value: Option<String>,
) -> i32 {
    let Some(kind) = translate_ohos_action_type(action_type) else {
        return OpStatus::InvalidArg as i32;
    };
    let node_bytes = node_id.into_bytes();
    let value_bytes = value.unwrap_or_default().into_bytes();
    // SAFETY: buffers outlive the owner-thread dispatch.
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_a11y_dispatch_action(
            e,
            kind as i32,
            node_bytes.as_ptr(),
            node_bytes.len(),
            value_bytes.as_ptr(),
            value_bytes.len(),
        )
    })
}

#[napi(js_name = "a11ySetPreferences")]
pub fn a11y_set_preferences(
    engine: i64,
    reduced_motion: bool,
    high_contrast: bool,
    text_scale_factor: f64,
) -> i32 {
    // SAFETY: dispatched onto the engine's owner thread.
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_a11y_set_preferences(
            e,
            reduced_motion,
            high_contrast,
            text_scale_factor as f32,
        )
    })
}

#[napi(js_name = "a11yFocusedNode")]
pub fn a11y_focused_node(engine: i64) -> Option<String> {
    with_engine(engine, move |e| {
        // SAFETY: dispatched onto the engine's owner thread.
        let (status, id) = unsafe { focused_a11y_node_on_engine(e) };
        if status == OpStatus::Ok && !id.is_empty() {
            Some(id)
        } else {
            None
        }
    })
    .flatten()
}
