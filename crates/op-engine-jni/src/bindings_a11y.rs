#![cfg(target_os = "android")]

//! Android JNI entry points for bidirectional UTF-16 `InputConnection`
//! (`TextInputClient`) and `AccessibilityNodeProvider` (`A11yActionIntent`).

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jfloat, jfloatArray, jint, jintArray, jlong, jstring};
use jni::JNIEnv;

use crate::bindings::{call_status, jstring_bytes, with_engine, VM};
use crate::bindings_media::guard_jint;
use crate::ime_a11y_bridge::{
    a11y_hit_test_on_engine, a11y_perform_action_on_engine, a11y_tree_snapshot_json_on_engine,
    focused_a11y_node_on_engine, marked_range_on_engine, selected_range_on_engine,
    text_for_range_on_engine, translate_android_a11y_action,
};
use crate::STATUS_CLOSING;

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextForRange<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    start_utf16: jint,
    end_utf16: jint,
) -> jstring {
    let snap = with_engine(engine, move |e| unsafe {
        text_for_range_on_engine(e, start_utf16.max(0) as u32, end_utf16.max(0) as u32)
    });
    match snap {
        Some(s) if s.status == op_engine_ffi::OpStatus::Ok => env
            .new_string(&s.text)
            .map(|js| js.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        _ => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextSelectedRange<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    ignore_disabled: jboolean,
    out_triplet: jintArray,
) -> jint {
    guard_jint(|| {
        let Some(snap) = with_engine(engine, move |e| unsafe {
            selected_range_on_engine(e, ignore_disabled != 0)
        }) else {
            return STATUS_CLOSING;
        };
        if snap.status != op_engine_ffi::OpStatus::Ok {
            return snap.status as jint;
        }
        let Some(env) = VM.get().and_then(|vm| vm.get_env().ok()) else {
            return STATUS_CLOSING;
        };
        let values = [
            if snap.has_selection { 1 } else { 0 },
            snap.start as i32,
            snap.end as i32,
            if snap.reversed { 1 } else { 0 },
        ];
        // SAFETY: `out_triplet` is the caller's writable jintArray of length >= 4.
        let array = unsafe { jni::objects::JIntArray::from_raw(out_triplet) };
        if env.set_int_array_region(&array, 0, &values).is_err() {
            return STATUS_CLOSING;
        }
        0
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextMarkedRange<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    out_triplet: jintArray,
) -> jint {
    guard_jint(|| {
        let Some(snap) = with_engine(engine, move |e| unsafe { marked_range_on_engine(e) }) else {
            return STATUS_CLOSING;
        };
        if snap.status != op_engine_ffi::OpStatus::Ok {
            return snap.status as jint;
        }
        let Some(env) = VM.get().and_then(|vm| vm.get_env().ok()) else {
            return STATUS_CLOSING;
        };
        let values = [
            if snap.has_marked { 1 } else { 0 },
            snap.start as i32,
            snap.end as i32,
        ];
        // SAFETY: `out_triplet` is the caller's writable jintArray of length >= 3.
        let array = unsafe { jni::objects::JIntArray::from_raw(out_triplet) };
        if env.set_int_array_region(&array, 0, &values).is_err() {
            return STATUS_CLOSING;
        }
        0
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextReplaceInRange<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    has_range: jboolean,
    start_utf16: jint,
    end_utf16: jint,
    text: JString<'local>,
) -> jint {
    let Some(bytes) = jstring_bytes(&mut env, &text) else {
        return STATUS_CLOSING;
    };
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_replace_in_range(
            e,
            has_range != 0,
            start_utf16.max(0) as u32,
            end_utf16.max(0) as u32,
            bytes.as_ptr(),
            bytes.len(),
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextDeleteSurrounding<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    before_utf16: jint,
    after_utf16: jint,
) -> jint {
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_delete_surrounding(
            e,
            before_utf16.max(0) as u32,
            after_utf16.max(0) as u32,
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextReplaceAndMark<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    has_range: jboolean,
    start_utf16: jint,
    end_utf16: jint,
    text: JString<'local>,
    has_new_selection: jboolean,
    new_sel_start: jint,
    new_sel_end: jint,
) -> jint {
    let Some(bytes) = jstring_bytes(&mut env, &text) else {
        return STATUS_CLOSING;
    };
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_replace_and_mark(
            e,
            has_range != 0,
            start_utf16.max(0) as u32,
            end_utf16.max(0) as u32,
            bytes.as_ptr(),
            bytes.len(),
            has_new_selection != 0,
            new_sel_start.max(0) as u32,
            new_sel_end.max(0) as u32,
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextSetComposingRegion<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    start_utf16: jint,
    end_utf16: jint,
) -> jint {
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_text_set_composing_region(
            e,
            start_utf16.max(0) as u32,
            end_utf16.max(0) as u32,
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeTextBoundsForRange<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    start_utf16: jint,
    end_utf16: jint,
    out: jfloatArray,
) -> jint {
    guard_jint(|| {
        let rect = with_engine(engine, move |e| {
            let mut rect = [0.0f32; 4];
            let status = unsafe {
                op_engine_ffi::op_text_bounds_for_range(
                    e,
                    start_utf16.max(0) as u32,
                    end_utf16.max(0) as u32,
                    rect.as_mut_ptr(),
                )
            };
            (status as i32, rect)
        })
        .unwrap_or((STATUS_CLOSING, [0.0; 4]));
        if rect.0 != 0 {
            return rect.0;
        }
        let Some(env) = VM.get().and_then(|vm| vm.get_env().ok()) else {
            return STATUS_CLOSING;
        };
        // SAFETY: `out` is the caller's writable jfloatArray of length >= 4.
        let array = unsafe { jni::objects::JFloatArray::from_raw(out) };
        if env.set_float_array_region(&array, 0, &rect.1).is_err() {
            return STATUS_CLOSING;
        }
        0
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeA11yDispatchAction<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    action_code: jint,
    node_id: JString<'local>,
    value: JString<'local>,
) -> jint {
    let Some(kind) = translate_android_a11y_action(action_code) else {
        return op_engine_ffi::OpStatus::InvalidArg as jint;
    };
    let Some(node_bytes) = jstring_bytes(&mut env, &node_id) else {
        return STATUS_CLOSING;
    };
    let value_bytes = jstring_bytes(&mut env, &value).unwrap_or_default();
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

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeA11ySetPreferences<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    reduced_motion: jboolean,
    high_contrast: jboolean,
    text_scale_factor: jfloat,
) -> jint {
    call_status(engine, move |e| unsafe {
        op_engine_ffi::op_a11y_set_preferences(
            e,
            reduced_motion != 0,
            high_contrast != 0,
            text_scale_factor,
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeA11yTreeSnapshot<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
) -> jstring {
    let snap = with_engine(engine, |e| unsafe { a11y_tree_snapshot_json_on_engine(e) });
    match snap {
        Some((op_engine_ffi::OpStatus::Ok, json)) => {
            let _ = crate::a11y_diff::sync_a11y_snapshot_and_diff(engine, &json);
            env.new_string(&json)
                .map(|js| js.into_raw())
                .unwrap_or(std::ptr::null_mut())
        }
        _ => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeA11yDrainEvents<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
) -> jstring {
    let json = crate::a11y_diff::drain_a11y_events_json(engine);
    env.new_string(&json)
        .map(|js| js.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeA11yHitTest<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    logical_x: jfloat,
    logical_y: jfloat,
) -> jstring {
    let hit = with_engine(engine, move |e| unsafe {
        a11y_hit_test_on_engine(e, logical_x, logical_y)
    });
    match hit {
        Some((op_engine_ffi::OpStatus::Ok, node_id)) if !node_id.is_empty() => env
            .new_string(&node_id)
            .map(|js| js.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        _ => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeA11yPerformAction<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
    action_code: jint,
    node_id: JString<'local>,
    value: JString<'local>,
) -> jint {
    let Some(node_bytes) = jstring_bytes(&mut env, &node_id) else {
        return STATUS_CLOSING;
    };
    let node_str = String::from_utf8_lossy(&node_bytes).into_owned();
    let value_str = jstring_bytes(&mut env, &value)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    call_status(engine, move |e| unsafe {
        a11y_perform_action_on_engine(e, action_code, &node_str, &value_str)
    })
}

#[no_mangle]
pub extern "system" fn Java_tech_zseven_openpencil_OpNative_nativeA11yFocusedNode<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    engine: jlong,
) -> jstring {
    let focused = with_engine(engine, |e| unsafe { focused_a11y_node_on_engine(e) });
    match focused {
        Some((op_engine_ffi::OpStatus::Ok, node_id)) if !node_id.is_empty() => env
            .new_string(&node_id)
            .map(|js| js.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        _ => std::ptr::null_mut(),
    }
}
