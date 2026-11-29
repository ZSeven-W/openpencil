//! Bidirectional UTF-16 [`jian_platform::text_input::TextInputClient`] bridge
//! and C ABI surface for `op-engine-ffi`.
//!
//! Covers all platform IME queries and mutations required by iOS `UITextInput`,
//! Android `InputConnection`, HarmonyOS `InputMethodController`, and Web IME
//! proxies:
//! - `text_for_range` (with surrogate-pair interior snapping)
//! - `selected_text_range` (direction-preserving UTF-16 selection)
//! - `marked_text_range` & `unmark_text`
//! - `replace_text_in_range` & Android `deleteSurroundingText`
//! - `replace_and_mark_text_in_range` & Android `setComposingRegion`
//! - `bounds_for_range` (real `jian-text` layout geometry)
//! - Nested coalesced edit batches (`begin_edit_batch` / `end_edit_batch`)

use std::ops::Range;

use jian_platform::text_input::{
    byte_to_utf16_offset, normalize_utf16_offset, normalize_utf16_range, utf16_len,
    utf16_to_byte_offset, InputRect, SelectionRange, TextInputClient, MAX_EDIT_BATCH_DEPTH,
};
use jian_platform::TextInputError;
use op_editor_ui::widgets::canvas_text_edit::text_edit_layout;

use crate::error::{read_utf8, write_bytes, FfiError, STRING_CAP};
use crate::lifecycle::{call_session, Session};
use crate::OpStatus;

/// Adapter implementing [`TextInputClient`] directly over a live [`Session`]'s
/// inline canvas text-edit session (`Session::state.ui.text_edit_input`).
pub(crate) struct SessionTextInputBridge<'a> {
    session: &'a mut Session,
}

impl<'a> SessionTextInputBridge<'a> {
    pub(crate) fn new(session: &'a mut Session) -> Self {
        Self { session }
    }

    fn require_focused(&self) -> Result<(), TextInputError> {
        if self.session.state.ui.text_editing.is_none() {
            return Err(TextInputError::NoFocusedField);
        }
        Ok(())
    }

    fn mark_mutated(&mut self) {
        if self.session.text_batch_depth > 0 {
            self.session.text_batch_dirty = true;
        } else {
            self.session.rebuild_scene();
            self.session.request_redraw();
        }
    }

    /// Commit any active composition so durable `text()` matches `effective_text()`
    /// before performing an explicit range splice.
    fn flatten_composition(&mut self) {
        if self
            .session
            .state
            .ui
            .text_edit_input
            .composition()
            .is_some()
        {
            let now_ms = self.session.now_ms;
            self.session.state.text_edit_commit_composition(now_ms);
        }
    }

    fn splice_durable_utf16(&mut self, range_utf16: Range<u32>, replacement: &str) {
        let now_ms = self.session.now_ms;
        let current = self.session.state.ui.text_edit_input.text().to_owned();
        let norm = normalize_utf16_range(&current, range_utf16);
        let start_b = utf16_to_byte_offset(&current, norm.start);
        let end_b = utf16_to_byte_offset(&current, norm.end);
        self.session
            .state
            .text_edit_select_range(start_b, end_b, now_ms);
        self.session.state.text_edit_insert(replacement, now_ms);
    }
}

impl TextInputClient for SessionTextInputBridge<'_> {
    fn text_for_range(
        &self,
        range_utf16: Range<u32>,
        adjusted_range: &mut Option<Range<u32>>,
    ) -> Result<String, TextInputError> {
        self.require_focused()?;
        let effective = self.session.state.ui.text_edit_input.effective_text();
        let norm = normalize_utf16_range(&effective, range_utf16.clone());
        if norm != range_utf16 {
            *adjusted_range = Some(norm.clone());
        } else {
            *adjusted_range = None;
        }
        let start_b = utf16_to_byte_offset(&effective, norm.start);
        let end_b = utf16_to_byte_offset(&effective, norm.end);
        Ok(effective[start_b..end_b].to_owned())
    }

    fn selected_text_range(
        &self,
        ignore_disabled_input: bool,
    ) -> Result<Option<SelectionRange>, TextInputError> {
        if self.session.state.ui.text_editing.is_none() {
            let _ = ignore_disabled_input;
            return Ok(None);
        }
        let input = &self.session.state.ui.text_edit_input;
        let effective = input.effective_text();
        let sel = input.effective_selection();
        let anchor = byte_to_utf16_offset(&effective, sel.anchor);
        let focus = byte_to_utf16_offset(&effective, sel.focus);
        Ok(Some(SelectionRange::from_anchor_focus(anchor, focus)))
    }

    fn marked_text_range(&self) -> Result<Option<Range<u32>>, TextInputError> {
        self.require_focused()?;
        let input = &self.session.state.ui.text_edit_input;
        let Some((start_b, end_b)) = input.effective_composing_range() else {
            return Ok(None);
        };
        let effective = input.effective_text();
        let start = byte_to_utf16_offset(&effective, start_b);
        let end = byte_to_utf16_offset(&effective, end_b);
        if start == end {
            Ok(None)
        } else {
            Ok(Some(start..end))
        }
    }

    fn unmark_text(&mut self) -> Result<(), TextInputError> {
        self.require_focused()?;
        if self
            .session
            .state
            .ui
            .text_edit_input
            .composition()
            .is_some()
        {
            let now_ms = self.session.now_ms;
            self.session.state.text_edit_commit_composition(now_ms);
            self.mark_mutated();
        }
        Ok(())
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<u32>>,
        text: &str,
    ) -> Result<(), TextInputError> {
        self.require_focused()?;
        let now_ms = self.session.now_ms;
        match range_utf16 {
            Some(explicit) => {
                self.flatten_composition();
                self.splice_durable_utf16(explicit, text);
            }
            None => {
                if self
                    .session
                    .state
                    .ui
                    .text_edit_input
                    .composition()
                    .is_some()
                {
                    self.session.state.text_edit_clear_composition();
                }
                self.session.state.text_edit_insert(text, now_ms);
            }
        }
        self.mark_mutated();
        Ok(())
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<u32>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<u32>>,
    ) -> Result<(), TextInputError> {
        self.require_focused()?;
        let now_ms = self.session.now_ms;
        if let Some(explicit) = range_utf16 {
            self.flatten_composition();
            self.splice_durable_utf16(explicit, "");
        }
        if new_text.is_empty() {
            self.session.state.text_edit_clear_composition();
            self.mark_mutated();
            return Ok(());
        }
        let new_len_u16 = utf16_len(new_text);
        let rel_sel = new_selected_range_utf16
            .map(|r| normalize_utf16_range(new_text, r))
            .unwrap_or(new_len_u16..new_len_u16);
        let sel_start_b = utf16_to_byte_offset(new_text, rel_sel.start);
        let sel_end_b = utf16_to_byte_offset(new_text, rel_sel.end);
        self.session.state.ui.text_edit_input.set_composing_text(
            new_text,
            sel_start_b,
            sel_end_b,
            now_ms,
        );
        self.mark_mutated();
        Ok(())
    }

    fn delete_surrounding_text(
        &mut self,
        before_utf16: u32,
        after_utf16: u32,
    ) -> Result<(), TextInputError> {
        self.require_focused()?;
        let Some(sel) = self.selected_text_range(false)? else {
            return Err(TextInputError::NoFocusedField);
        };
        self.flatten_composition();
        let mut deleted_before = 0_u32;
        if after_utf16 > 0 {
            let after_end = sel.range.end.saturating_add(after_utf16);
            let mut adjusted = None;
            let _ = self.text_for_range(sel.range.end..after_end, &mut adjusted)?;
            let del = adjusted.unwrap_or(sel.range.end..after_end);
            if del.start < del.end {
                self.splice_durable_utf16(del, "");
            }
        }
        if before_utf16 > 0 {
            let before_start = sel.range.start.saturating_sub(before_utf16);
            let mut adjusted = None;
            let _ = self.text_for_range(before_start..sel.range.start, &mut adjusted)?;
            let del = adjusted.unwrap_or(before_start..sel.range.start);
            if del.start < del.end {
                deleted_before = del.end - del.start;
                self.splice_durable_utf16(del, "");
            }
        }
        let new_start = sel.range.start.saturating_sub(deleted_before);
        let new_end = sel.range.end.saturating_sub(deleted_before);
        let restored = SelectionRange {
            range: new_start..new_end,
            reversed: sel.reversed,
        };
        self.set_selected_range(restored)?;
        self.mark_mutated();
        Ok(())
    }

    fn bounds_for_range(
        &self,
        range_utf16: Range<u32>,
    ) -> Result<Option<InputRect>, TextInputError> {
        self.require_focused()?;
        let Some(editing) = self.session.state.ui.text_editing.as_ref() else {
            return Ok(None);
        };
        let Some(page) = self.session.scene.active_page() else {
            return Ok(None);
        };
        let Some(node) = crate::render::find_node(&page.children, editing.as_str()) else {
            return Ok(None);
        };
        let effective = self.session.state.ui.text_edit_input.effective_text();
        let norm = normalize_utf16_range(&effective, range_utf16);
        let base_len = node.text.as_deref().map(str::len).unwrap_or(0);
        let start_b = utf16_to_byte_offset(&effective, norm.start).min(base_len);
        let end_b = utf16_to_byte_offset(&effective, norm.end).min(base_len);

        #[cfg(feature = "wgpu-backend")]
        let mut measure = crate::measure::MeasureOnly {
            inner: self.session.wgpu_engine.text_engine().as_ref(),
        };
        #[cfg(not(feature = "wgpu-backend"))]
        let mut measure = crate::measure::MeasureOnly {
            _marker: std::marker::PhantomData,
        };
        let layout = text_edit_layout(&mut measure, node);
        let (x0, y0) = layout.caret_position(&mut measure, start_b);
        let (x1, y1) = layout.caret_position(&mut measure, end_b);

        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1) + layout.line_h;

        let zoom = self.session.zoom;
        let x = self.session.insets.left + self.session.viewport_origin.x + min_x * zoom;
        let y = self.session.insets.top + self.session.viewport_origin.y + min_y * zoom;
        let width = ((max_x - min_x) * zoom).max((1.0 / zoom).max(1.0));
        let height = ((max_y - min_y) * zoom).max(layout.line_h * zoom);
        Ok(Some(InputRect {
            x,
            y,
            width,
            height,
        }))
    }

    fn set_selected_range(&mut self, selection: SelectionRange) -> Result<(), TextInputError> {
        self.require_focused()?;
        let now_ms = self.session.now_ms;
        let durable = self.session.state.ui.text_edit_input.text().to_owned();
        let anchor_u16 = normalize_utf16_offset(&durable, selection.anchor());
        let focus_u16 = normalize_utf16_offset(&durable, selection.focus());
        let anchor_b = utf16_to_byte_offset(&durable, anchor_u16);
        let focus_b = utf16_to_byte_offset(&durable, focus_u16);
        self.session
            .state
            .text_edit_select_range(anchor_b, focus_b, now_ms);
        if self.session.text_batch_depth == 0 {
            self.session.request_redraw();
        } else {
            self.session.text_batch_dirty = true;
        }
        Ok(())
    }

    fn begin_edit_batch(&mut self) -> Result<(), TextInputError> {
        if self.session.text_batch_depth >= MAX_EDIT_BATCH_DEPTH {
            return Err(TextInputError::BatchDepthExceeded(MAX_EDIT_BATCH_DEPTH));
        }
        self.session.text_batch_depth += 1;
        Ok(())
    }

    fn end_edit_batch(&mut self) -> Result<(), TextInputError> {
        if self.session.text_batch_depth == 0 {
            return Err(TextInputError::BatchUnderflow);
        }
        self.session.text_batch_depth -= 1;
        if self.session.text_batch_depth == 0 && self.session.text_batch_dirty {
            self.session.text_batch_dirty = false;
            self.session.rebuild_scene();
            self.session.request_redraw();
        }
        Ok(())
    }
}

fn map_text_input_err(err: TextInputError) -> FfiError {
    let status = match &err {
        TextInputError::NoFocusedField => OpStatus::NoFocus,
        TextInputError::GeometryUnavailable => OpStatus::NotReady,
        TextInputError::InvalidUtf16Range { .. }
        | TextInputError::BatchDepthExceeded(_)
        | TextInputError::BatchUnderflow => OpStatus::InvalidArg,
    };
    FfiError::new(status, err.to_string())
}

/// Read the UTF-8 text covering UTF-16 range `[start_utf16, end_utf16)`.
///
/// # Safety
///
/// `engine` must be live; output pointers must be writable when non-null.
#[no_mangle]
pub unsafe extern "C" fn op_text_for_range(
    engine: *mut crate::OpEngine,
    start_utf16: u32,
    end_utf16: u32,
    buffer: *mut u8,
    capacity: usize,
    required: *mut usize,
    adjusted_start_out: *mut u32,
    adjusted_end_out: *mut u32,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let mut adjusted = None;
            let text = SessionTextInputBridge::new(session)
                .text_for_range(start_utf16..end_utf16, &mut adjusted)
                .map_err(map_text_input_err)?;
            let eff = adjusted.unwrap_or(start_utf16..end_utf16);
            if !adjusted_start_out.is_null() {
                adjusted_start_out.write(eff.start);
            }
            if !adjusted_end_out.is_null() {
                adjusted_end_out.write(eff.end);
            }
            write_bytes(text.as_bytes(), buffer, capacity, required)
        })
    }
}

/// Query the active UTF-16 selection range and direction.
///
/// # Safety
///
/// `engine` must be live and all output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn op_text_selected_range(
    engine: *mut crate::OpEngine,
    ignore_disabled_input: bool,
    out_start: *mut u32,
    out_end: *mut u32,
    out_reversed: *mut bool,
    out_has_selection: *mut bool,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            if out_start.is_null()
                || out_end.is_null()
                || out_reversed.is_null()
                || out_has_selection.is_null()
            {
                return Err(FfiError::invalid("selection output pointer is null"));
            }
            let sel = SessionTextInputBridge::new(session)
                .selected_text_range(ignore_disabled_input)
                .map_err(map_text_input_err)?;
            match sel {
                Some(s) => {
                    out_start.write(s.range.start);
                    out_end.write(s.range.end);
                    out_reversed.write(s.reversed);
                    out_has_selection.write(true);
                }
                None => {
                    out_start.write(0);
                    out_end.write(0);
                    out_reversed.write(false);
                    out_has_selection.write(false);
                }
            }
            Ok(())
        })
    }
}

/// Query the active IME composition (marked) UTF-16 range.
///
/// # Safety
///
/// `engine` must be live and all output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn op_text_marked_range(
    engine: *mut crate::OpEngine,
    out_start: *mut u32,
    out_end: *mut u32,
    out_has_marked: *mut bool,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            if out_start.is_null() || out_end.is_null() || out_has_marked.is_null() {
                return Err(FfiError::invalid("marked-range output pointer is null"));
            }
            let marked = SessionTextInputBridge::new(session)
                .marked_text_range()
                .map_err(map_text_input_err)?;
            match marked {
                Some(r) => {
                    out_start.write(r.start);
                    out_end.write(r.end);
                    out_has_marked.write(true);
                }
                None => {
                    out_start.write(0);
                    out_end.write(0);
                    out_has_marked.write(false);
                }
            }
            Ok(())
        })
    }
}

/// Replace an optional UTF-16 range (or current marked/selected span when
/// `has_range == false`) with UTF-8 `text`, clearing any marked span.
///
/// # Safety
///
/// `engine` must be live and `text_ptr` must cover `text_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn op_text_replace_in_range(
    engine: *mut crate::OpEngine,
    has_range: bool,
    start_utf16: u32,
    end_utf16: u32,
    text_ptr: *const u8,
    text_len: usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let text = read_utf8(text_ptr, text_len, STRING_CAP, "replacement text")?;
            let range = has_range.then_some(start_utf16..end_utf16);
            SessionTextInputBridge::new(session)
                .replace_text_in_range(range, &text)
                .map_err(map_text_input_err)
        })
    }
}

/// Android `InputConnection.deleteSurroundingText`: delete `before_utf16` code
/// units before selection start and `after_utf16` code units after selection end.
///
/// # Safety
///
/// `engine` must be live and called on its owner thread.
#[no_mangle]
pub unsafe extern "C" fn op_text_delete_surrounding(
    engine: *mut crate::OpEngine,
    before_utf16: u32,
    after_utf16: u32,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            SessionTextInputBridge::new(session)
                .delete_surrounding_text(before_utf16, after_utf16)
                .map_err(map_text_input_err)
        })
    }
}

/// Replace an optional UTF-16 range and mark the inserted text as active IME
/// composition, with an optional relative selection range inside `text`.
///
/// # Safety
///
/// `engine` must be live and `text_ptr` must cover `text_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn op_text_replace_and_mark(
    engine: *mut crate::OpEngine,
    has_range: bool,
    start_utf16: u32,
    end_utf16: u32,
    text_ptr: *const u8,
    text_len: usize,
    has_new_selection: bool,
    new_sel_start: u32,
    new_sel_end: u32,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let text = read_utf8(text_ptr, text_len, STRING_CAP, "marked text")?;
            let range = has_range.then_some(start_utf16..end_utf16);
            let new_sel = has_new_selection.then_some(new_sel_start..new_sel_end);
            SessionTextInputBridge::new(session)
                .replace_and_mark_text_in_range(range, &text, new_sel)
                .map_err(map_text_input_err)
        })
    }
}

/// Android `InputConnection.setComposingRegion`: mark an existing UTF-16 span
/// as active composition without changing its characters.
///
/// # Safety
///
/// `engine` must be live and called on its owner thread.
#[no_mangle]
pub unsafe extern "C" fn op_text_set_composing_region(
    engine: *mut crate::OpEngine,
    start_utf16: u32,
    end_utf16: u32,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            SessionTextInputBridge::new(session)
                .set_composing_region(start_utf16..end_utf16)
                .map_err(map_text_input_err)
        })
    }
}

/// Surface-logical bounding rectangle covering UTF-16 range `[start_utf16, end_utf16)`.
/// Writes `[x, y, width, height]` into `out_rect`.
///
/// # Safety
///
/// `engine` must be live and `out_rect` must cover 4 writable floats.
#[no_mangle]
pub unsafe extern "C" fn op_text_bounds_for_range(
    engine: *mut crate::OpEngine,
    start_utf16: u32,
    end_utf16: u32,
    out_rect: *mut f32,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            if out_rect.is_null() {
                return Err(FfiError::invalid("bounds output pointer is null"));
            }
            let Some(rect) = SessionTextInputBridge::new(session)
                .bounds_for_range(start_utf16..end_utf16)
                .map_err(map_text_input_err)?
            else {
                return Err(FfiError::new(OpStatus::NoFocus, "no text edit in progress"));
            };
            out_rect.write(rect.x);
            out_rect.add(1).write(rect.y);
            out_rect.add(2).write(rect.width);
            out_rect.add(3).write(rect.height);
            Ok(())
        })
    }
}

/// Begin a coalesced edit batch (matching Android `beginBatchEdit`).
///
/// # Safety
///
/// `engine` must be live and called on its owner thread.
#[no_mangle]
pub unsafe extern "C" fn op_text_begin_batch(engine: *mut crate::OpEngine) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            SessionTextInputBridge::new(session)
                .begin_edit_batch()
                .map_err(map_text_input_err)
        })
    }
}

/// End a coalesced edit batch, flushing pending scene rebuild + redraw when
/// the outermost batch closes.
///
/// # Safety
///
/// `engine` must be live and called on its owner thread.
#[no_mangle]
pub unsafe extern "C" fn op_text_end_batch(engine: *mut crate::OpEngine) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            SessionTextInputBridge::new(session)
                .end_edit_batch()
                .map_err(map_text_input_err)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desc::{Callbacks, CreateOptions};
    use op_editor_core::NodeId;

    fn text_session(initial: &str) -> Session {
        let doc = serde_json::json!({
            "version": "1.0.0",
            "children": [{
                "type": "text",
                "id": "title",
                "x": 20,
                "y": 40,
                "width": 300,
                "height": 48,
                "content": initial,
                "fontSize": 18
            }]
        })
        .to_string();
        let mut session = Session::new(CreateOptions {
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
        .expect("session");
        assert!(session.state.start_text_edit(NodeId::new("title")));
        session.rebuild_scene();
        session
    }

    #[test]
    fn bidirectional_text_for_range_snaps_surrogate_pairs() {
        let mut session = text_session("Hi 👋 世界");
        let bridge = SessionTextInputBridge::new(&mut session);
        // "Hi " = 3 UTF-16, "👋" = 2 UTF-16 (3..5), " " = 1 (5..6), "世界" = 2 (6..8)
        let mut adjusted = None;
        let slice = bridge.text_for_range(4..7, &mut adjusted).expect("read");
        assert_eq!(adjusted, Some(3..7));
        assert_eq!(slice, "👋 世");
    }

    #[test]
    fn delete_surrounding_text_preserves_selection_and_handles_emoji() {
        let mut session = text_session("ab👋cd");
        let mut bridge = SessionTextInputBridge::new(&mut session);
        // Select "👋" (UTF-16 2..4)
        bridge
            .set_selected_range(SelectionRange::from_anchor_focus(2, 4))
            .expect("select");
        bridge
            .delete_surrounding_text(1, 1)
            .expect("delete surrounding");
        let mut adj = None;
        assert_eq!(bridge.text_for_range(0..100, &mut adj).unwrap(), "a👋d");
        let sel = bridge.selected_text_range(false).unwrap().unwrap();
        assert_eq!(sel.range, 1..3);
    }

    #[test]
    fn set_composing_region_and_replace_and_mark_cjk_flow() {
        let mut session = text_session("hello world");
        let mut bridge = SessionTextInputBridge::new(&mut session);
        bridge
            .set_composing_region(6..11)
            .expect("composing region");
        assert_eq!(bridge.marked_text_range().unwrap(), Some(6..11));

        // Replace marked range with CJK preedit, then commit.
        bridge
            .replace_and_mark_text_in_range(None, "你好", Some(2..2))
            .expect("cjk preedit");
        assert_eq!(bridge.marked_text_range().unwrap(), Some(6..8));
        let mut adj = None;
        assert_eq!(
            bridge.text_for_range(0..20, &mut adj).unwrap(),
            "hello 你好"
        );

        bridge.unmark_text().expect("commit");
        assert_eq!(bridge.marked_text_range().unwrap(), None);
        assert_eq!(
            bridge.text_for_range(0..20, &mut adj).unwrap(),
            "hello 你好"
        );
    }

    #[test]
    fn bounds_for_range_and_edit_batches_work_with_jian_text() {
        let mut session = text_session("OpenPencil");
        let mut bridge = SessionTextInputBridge::new(&mut session);
        let rect = bridge.bounds_for_range(0..4).unwrap().expect("rect");
        assert!(rect.width > 0.0 && rect.height > 0.0);

        bridge.begin_edit_batch().expect("batch 1");
        bridge.begin_edit_batch().expect("batch 2");
        bridge
            .replace_text_in_range(Some(4..10), "Studio")
            .expect("replace");
        bridge.end_edit_batch().expect("end 2");
        bridge.end_edit_batch().expect("end 1");
        assert!(matches!(
            bridge.end_edit_batch(),
            Err(TextInputError::BatchUnderflow)
        ));
        let mut adj = None;
        assert_eq!(
            bridge.text_for_range(0..20, &mut adj).unwrap(),
            "OpenStudio"
        );
    }
}
