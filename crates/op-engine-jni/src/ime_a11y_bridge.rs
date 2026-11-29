//! Host-testable bidirectional UTF-16 `TextInputClient` and 7-platform
//! `A11yActionIntent` bridge shared by `op-engine-jni` (Android) and host tests.

use op_engine_ffi::{OpA11yActionKind, OpEngine, OpStatus};

/// Android `AccessibilityNodeInfo` action constants mapped to [`OpA11yActionKind`].
pub const ANDROID_ACTION_FOCUS: i32 = 1;
pub const ANDROID_ACTION_CLICK: i32 = 16;
pub const ANDROID_ACTION_ACCESSIBILITY_FOCUS: i32 = 64;
pub const ANDROID_ACTION_SCROLL_FORWARD: i32 = 4096;
pub const ANDROID_ACTION_SCROLL_BACKWARD: i32 = 8192;
pub const ANDROID_ACTION_DISMISS: i32 = 1_048_576;
pub const ANDROID_ACTION_SET_TEXT: i32 = 2_097_152;
pub const ANDROID_ACTION_SHOW_ON_SCREEN: i32 = 16_908_342;

/// Translate an Android `AccessibilityNodeInfo` action bitmask or canonical
/// [`OpA11yActionKind`] integer into [`OpA11yActionKind`].
pub fn translate_android_a11y_action(action_code: i32) -> Option<OpA11yActionKind> {
    if let Ok(canonical) = OpA11yActionKind::try_from(action_code) {
        return Some(canonical);
    }
    match action_code {
        ANDROID_ACTION_FOCUS | ANDROID_ACTION_ACCESSIBILITY_FOCUS => Some(OpA11yActionKind::Focus),
        ANDROID_ACTION_CLICK => Some(OpA11yActionKind::Click),
        ANDROID_ACTION_SCROLL_FORWARD => Some(OpA11yActionKind::Increment),
        ANDROID_ACTION_SCROLL_BACKWARD => Some(OpA11yActionKind::Decrement),
        ANDROID_ACTION_SET_TEXT => Some(OpA11yActionKind::SetValue),
        ANDROID_ACTION_SHOW_ON_SCREEN => Some(OpA11yActionKind::ScrollIntoView),
        ANDROID_ACTION_DISMISS => Some(OpA11yActionKind::Dismiss),
        _ => None,
    }
}

/// Owned result of [`text_for_range_on_engine`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextRangeSnapshot {
    pub status: OpStatus,
    pub text: String,
    pub adjusted_start: u32,
    pub adjusted_end: u32,
}

/// Owned result of [`selected_range_on_engine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SelectedRangeSnapshot {
    pub status: OpStatus,
    pub start: u32,
    pub end: u32,
    pub reversed: bool,
    pub has_selection: bool,
}

/// Owned result of [`marked_range_on_engine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MarkedRangeSnapshot {
    pub status: OpStatus,
    pub start: u32,
    pub end: u32,
    pub has_marked: bool,
}

/// Two-phase UTF-16 `text_for_range` read on the engine owner thread.
///
/// # Safety
///
/// `engine` must be a live `OpEngine` pointer called on its owner thread.
pub unsafe fn text_for_range_on_engine(
    engine: *mut OpEngine,
    start_utf16: u32,
    end_utf16: u32,
) -> TextRangeSnapshot {
    let mut required = 0usize;
    let mut adj_start = start_utf16;
    let mut adj_end = end_utf16;
    let status = unsafe {
        op_engine_ffi::op_text_for_range(
            engine,
            start_utf16,
            end_utf16,
            std::ptr::null_mut(),
            0,
            &mut required,
            &mut adj_start,
            &mut adj_end,
        )
    };
    if status != OpStatus::Ok {
        return TextRangeSnapshot {
            status,
            text: String::new(),
            adjusted_start: 0,
            adjusted_end: 0,
        };
    }
    if required == 0 {
        return TextRangeSnapshot {
            status: OpStatus::Ok,
            text: String::new(),
            adjusted_start: adj_start,
            adjusted_end: adj_end,
        };
    }
    let mut buf = vec![0u8; required];
    let mut written = 0usize;
    let status = unsafe {
        op_engine_ffi::op_text_for_range(
            engine,
            start_utf16,
            end_utf16,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
            &mut adj_start,
            &mut adj_end,
        )
    };
    buf.truncate(written.min(buf.len()));
    TextRangeSnapshot {
        status,
        text: String::from_utf8_lossy(&buf).into_owned(),
        adjusted_start: adj_start,
        adjusted_end: adj_end,
    }
}

/// Query UTF-16 selected range on the engine owner thread.
///
/// # Safety
///
/// `engine` must be a live `OpEngine` pointer called on its owner thread.
pub unsafe fn selected_range_on_engine(
    engine: *mut OpEngine,
    ignore_disabled: bool,
) -> SelectedRangeSnapshot {
    let (mut start, mut end, mut reversed, mut has_selection) = (0u32, 0u32, false, false);
    let status = unsafe {
        op_engine_ffi::op_text_selected_range(
            engine,
            ignore_disabled,
            &mut start,
            &mut end,
            &mut reversed,
            &mut has_selection,
        )
    };
    SelectedRangeSnapshot {
        status,
        start,
        end,
        reversed,
        has_selection,
    }
}

/// Query UTF-16 marked (composing) range on the engine owner thread.
///
/// # Safety
///
/// `engine` must be a live `OpEngine` pointer called on its owner thread.
pub unsafe fn marked_range_on_engine(engine: *mut OpEngine) -> MarkedRangeSnapshot {
    let (mut start, mut end, mut has_marked) = (0u32, 0u32, false);
    let status = unsafe {
        op_engine_ffi::op_text_marked_range(engine, &mut start, &mut end, &mut has_marked)
    };
    MarkedRangeSnapshot {
        status,
        start,
        end,
        has_marked,
    }
}

/// Query the currently focused accessibility node id on the engine owner thread.
///
/// # Safety
///
/// `engine` must be a live `OpEngine` pointer called on its owner thread.
pub unsafe fn focused_a11y_node_on_engine(engine: *mut OpEngine) -> (OpStatus, String) {
    let mut required = 0usize;
    let status = unsafe {
        op_engine_ffi::op_a11y_focused_node(engine, std::ptr::null_mut(), 0, &mut required)
    };
    if status != OpStatus::Ok || required == 0 {
        return (status, String::new());
    }
    let mut buf = vec![0u8; required];
    let mut written = 0usize;
    let status = unsafe {
        op_engine_ffi::op_a11y_focused_node(engine, buf.as_mut_ptr(), buf.len(), &mut written)
    };
    buf.truncate(written.min(buf.len()));
    (status, String::from_utf8_lossy(&buf).into_owned())
}

/// Two-phase UTF-8 JSON accessibility tree snapshot read on the engine owner thread.
///
/// # Safety
///
/// `engine` must be a live `OpEngine` pointer called on its owner thread.
pub unsafe fn a11y_tree_snapshot_json_on_engine(engine: *mut OpEngine) -> (OpStatus, String) {
    let mut required = 0usize;
    let status = unsafe {
        op_engine_ffi::op_a11y_tree_snapshot_json(engine, std::ptr::null_mut(), 0, &mut required)
    };
    if status != OpStatus::Ok || required == 0 {
        return (status, String::new());
    }
    let mut buf = vec![0u8; required];
    let mut written = 0usize;
    let status = unsafe {
        op_engine_ffi::op_a11y_tree_snapshot_json(engine, buf.as_mut_ptr(), buf.len(), &mut written)
    };
    buf.truncate(written.min(buf.len()));
    (status, String::from_utf8_lossy(&buf).into_owned())
}

/// Spatial hit-test of the accessibility tree at surface-logical `(x, y)` on
/// the engine owner thread.
///
/// # Safety
///
/// `engine` must be a live `OpEngine` pointer called on its owner thread.
pub unsafe fn a11y_hit_test_on_engine(
    engine: *mut OpEngine,
    logical_x: f32,
    logical_y: f32,
) -> (OpStatus, String) {
    let mut required = 0usize;
    let status = unsafe {
        op_engine_ffi::op_a11y_hit_test(
            engine,
            logical_x,
            logical_y,
            std::ptr::null_mut(),
            0,
            &mut required,
        )
    };
    if status != OpStatus::Ok || required == 0 {
        return (status, String::new());
    }
    let mut buf = vec![0u8; required];
    let mut written = 0usize;
    let status = unsafe {
        op_engine_ffi::op_a11y_hit_test(
            engine,
            logical_x,
            logical_y,
            buf.as_mut_ptr(),
            buf.len(),
            &mut written,
        )
    };
    buf.truncate(written.min(buf.len()));
    (status, String::from_utf8_lossy(&buf).into_owned())
}

/// Perform a translated Android/canonical accessibility action on the engine owner thread.
///
/// # Safety
///
/// `engine` must be a live `OpEngine` pointer called on its owner thread.
pub unsafe fn a11y_perform_action_on_engine(
    engine: *mut OpEngine,
    action_code: i32,
    node_id: &str,
    value: &str,
) -> OpStatus {
    let Some(kind) = translate_android_a11y_action(action_code) else {
        return OpStatus::InvalidArg;
    };
    unsafe {
        op_engine_ffi::op_a11y_perform_action(
            engine,
            kind as i32,
            node_id.as_ptr(),
            node_id.len(),
            value.as_ptr(),
            value.len(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_engine_ffi::OpCreateDesc;
    use std::ptr;

    fn create_test_engine(doc: &str) -> *mut OpEngine {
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
        let mut engine: *mut OpEngine = ptr::null_mut();
        let status = unsafe { op_engine_ffi::op_create(&desc, &mut engine) };
        assert_eq!(status, OpStatus::Ok);
        assert!(!engine.is_null());
        engine
    }

    #[test]
    fn android_action_mapping_covers_all_seven_intents() {
        assert_eq!(
            translate_android_a11y_action(ANDROID_ACTION_ACCESSIBILITY_FOCUS),
            Some(OpA11yActionKind::Focus)
        );
        assert_eq!(
            translate_android_a11y_action(ANDROID_ACTION_CLICK),
            Some(OpA11yActionKind::Click)
        );
        assert_eq!(
            translate_android_a11y_action(ANDROID_ACTION_SCROLL_FORWARD),
            Some(OpA11yActionKind::Increment)
        );
        assert_eq!(
            translate_android_a11y_action(ANDROID_ACTION_SCROLL_BACKWARD),
            Some(OpA11yActionKind::Decrement)
        );
        assert_eq!(
            translate_android_a11y_action(ANDROID_ACTION_SET_TEXT),
            Some(OpA11yActionKind::SetValue)
        );
        assert_eq!(
            translate_android_a11y_action(ANDROID_ACTION_SHOW_ON_SCREEN),
            Some(OpA11yActionKind::ScrollIntoView)
        );
        assert_eq!(
            translate_android_a11y_action(ANDROID_ACTION_DISMISS),
            Some(OpA11yActionKind::Dismiss)
        );
    }

    #[test]
    fn tree_snapshot_hit_test_and_perform_action_bridge_round_trip() {
        let doc = r#"{"version":"1.0.0","children":[{"type":"text","id":"title","name":"Hero Title","x":30,"y":50,"width":220,"height":44,"content":"Hello","fontSize":18}]}"#;
        let engine = create_test_engine(doc);
        let (status, json) = unsafe { a11y_tree_snapshot_json_on_engine(engine) };
        assert_eq!(status, OpStatus::Ok);
        assert!(json.contains("\"Hero Title\""));
        assert!(json.contains("\"canvas_root\""));

        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        let node = parsed["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "title")
            .expect("title node");
        let cx = (node["bounds"]["x"].as_f64().unwrap()
            + node["bounds"]["width"].as_f64().unwrap() * 0.5) as f32;
        let cy = (node["bounds"]["y"].as_f64().unwrap()
            + node["bounds"]["height"].as_f64().unwrap() * 0.5) as f32;
        let (hit_status, hit_id) = unsafe { a11y_hit_test_on_engine(engine, cx, cy) };
        assert_eq!(hit_status, OpStatus::Ok);
        assert_eq!(hit_id, "title");

        let perf_status = unsafe {
            a11y_perform_action_on_engine(engine, ANDROID_ACTION_SET_TEXT, "title", "TalkBack")
        };
        assert_eq!(perf_status, OpStatus::Ok);
        let (focus_status, focused) = unsafe { focused_a11y_node_on_engine(engine) };
        assert_eq!(focus_status, OpStatus::Ok);
        assert_eq!(focused, "title");

        assert_eq!(unsafe { op_engine_ffi::op_destroy(engine) }, OpStatus::Ok);
    }

    #[test]
    fn bidirectional_ime_and_a11y_round_trip_through_c_abi() {
        let doc = r#"{"version":"1.0.0","children":[{"type":"text","id":"label","x":20,"y":40,"width":240,"height":40,"content":"Hi 👋 world","fontSize":16}]}"#;
        let engine = create_test_engine(doc);
        unsafe {
            let id = b"label";
            assert_eq!(
                op_engine_ffi::op_text_begin(engine, id.as_ptr(), id.len()),
                OpStatus::Ok
            );
            // Read surrogate-snapped range 4..8 ("👋 wo")
            let snap = text_for_range_on_engine(engine, 4, 8);
            assert_eq!(snap.status, OpStatus::Ok);
            assert_eq!(snap.adjusted_start, 3);
            assert_eq!(snap.adjusted_end, 8);
            assert_eq!(snap.text, "👋 wo");

            // setComposingRegion on "world" (UTF-16 6..11)
            assert_eq!(
                op_engine_ffi::op_text_set_composing_region(engine, 6, 11),
                OpStatus::Ok
            );
            let marked = marked_range_on_engine(engine);
            assert_eq!(marked.status, OpStatus::Ok);
            assert!(marked.has_marked);
            assert_eq!((marked.start, marked.end), (6, 11));

            // Replace marked span with CJK and commit
            let cjk = "世界";
            assert_eq!(
                op_engine_ffi::op_text_replace_and_mark(
                    engine,
                    false,
                    0,
                    0,
                    cjk.as_ptr(),
                    cjk.len(),
                    true,
                    2,
                    2,
                ),
                OpStatus::Ok
            );
            assert_eq!(
                op_engine_ffi::op_ime_commit_composition(engine),
                OpStatus::Ok
            );

            // bounds_for_range returns finite non-zero geometry
            let mut rect = [0.0f32; 4];
            assert_eq!(
                op_engine_ffi::op_text_bounds_for_range(engine, 0, 5, rect.as_mut_ptr()),
                OpStatus::Ok
            );
            assert!(rect[2] > 0.0 && rect[3] > 0.0);

            // Dispatch SetValue via A11y C ABI and verify focused node
            let val = b"42";
            assert_eq!(
                op_engine_ffi::op_a11y_dispatch_action(
                    engine,
                    OpA11yActionKind::SetValue as i32,
                    id.as_ptr(),
                    id.len(),
                    val.as_ptr(),
                    val.len(),
                ),
                OpStatus::Ok
            );
            let (st, focused) = focused_a11y_node_on_engine(engine);
            assert_eq!(st, OpStatus::Ok);
            assert_eq!(focused, "label");
            assert_eq!(
                op_engine_ffi::op_a11y_set_preferences(engine, true, true, 1.5),
                OpStatus::Ok
            );
            let sel = selected_range_on_engine(engine, false);
            assert_eq!(sel.status, OpStatus::Ok);
            assert!(sel.has_selection);
            assert_eq!(op_engine_ffi::op_destroy(engine), OpStatus::Ok);
        }
    }
}
