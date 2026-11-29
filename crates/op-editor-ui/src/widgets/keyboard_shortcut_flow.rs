//! Shared host-level keyboard shortcut helpers (duplicate, paste, chat vertical
//! caret) reused by both `op-host-native` and `op-host-web`.

use crate::widgets::AIChatPlaceholder;
use crate::Rect;
use op_editor_core::host_keyboard_transitions as shared;
use op_editor_core::id_allocator::IdAllocError;
use op_editor_core::{DocumentIdAllocator, EditorState};

/// Outcome of a duplicate or paste shortcut that may allocate collaborative IDs.
#[derive(Debug)]
pub enum AllocatorEditOutcome {
    /// Mutation applied (dirty flag should be set).
    Changed,
    /// No-op (empty selection or empty clipboard).
    Unchanged,
    /// Collaborative ID allocation failed (host should surface error toast).
    CollabIdError(IdAllocError),
}

/// Duplicate the current selection using the active collaborative ID allocator
/// when present, or the local monotonic node ID counter otherwise.
pub fn duplicate_selection_for_host(
    state: &mut EditorState,
    collab_id_allocator: Option<&mut DocumentIdAllocator>,
    next_node_id: &mut u64,
) -> AllocatorEditOutcome {
    let result = if let Some(allocator) = collab_id_allocator {
        if state.selection.is_empty() {
            Ok(None)
        } else {
            let snapshot = state.snapshot_for_history();
            let res = state.duplicate_selected_with_allocator(allocator, 10.0);
            if res.as_ref().is_ok_and(Option::is_some) {
                state.history_push_past(snapshot);
            }
            res
        }
    } else {
        Ok(shared::duplicate_selection(state, next_node_id)
            .then_some(state.selection.anchor.clone()))
    };
    match result {
        Ok(Some(_)) => AllocatorEditOutcome::Changed,
        Ok(None) => AllocatorEditOutcome::Unchanged,
        Err(error) => AllocatorEditOutcome::CollabIdError(error),
    }
}

/// Paste the internal clipboard using the active collaborative ID allocator
/// when present, or the local monotonic node ID counter otherwise.
pub fn paste_clipboard_for_host(
    state: &mut EditorState,
    collab_id_allocator: Option<&mut DocumentIdAllocator>,
    next_node_id: &mut u64,
) -> AllocatorEditOutcome {
    let result = if let Some(allocator) = collab_id_allocator {
        if state.clipboard.is_empty() {
            Ok(Vec::new())
        } else {
            let snapshot = state.snapshot_for_history();
            let res = state.paste_clipboard_with_allocator(allocator, 10.0);
            if res.as_ref().is_ok_and(|ids| !ids.is_empty()) {
                state.history_push_past(snapshot);
            }
            res
        }
    } else {
        let pasted = shared::paste_clipboard_at_default_offset(state, next_node_id);
        Ok(if pasted {
            vec![state.selection.anchor.clone()]
        } else {
            Vec::new()
        })
    };
    match result {
        Ok(ids) if !ids.is_empty() => AllocatorEditOutcome::Changed,
        Ok(_) => AllocatorEditOutcome::Unchanged,
        Err(error) => AllocatorEditOutcome::CollabIdError(error),
    }
}

/// Outcome of vertical (Up/Down) caret navigation inside the AI chat input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatVerticalCaretOutcome {
    /// Chat input is not focused — caller may fall through to canvas nudge.
    NotFocused,
    /// Key consumed without mutating caret (e.g. IME preedit active or no chat rect).
    ConsumedUnchanged,
    /// Caret moved — caller should mark dirty and consume the key.
    Moved,
}

/// Move the AI chat input caret by one visual line within `chat_rect`.
pub fn chat_input_vertical_caret(
    state: &mut EditorState,
    chat_rect: Option<Rect>,
    down: bool,
    extend: bool,
    now_ms: u64,
) -> ChatVerticalCaretOutcome {
    if !state.chat.focused {
        return ChatVerticalCaretOutcome::NotFocused;
    }
    if state.chat.input.composition().is_some() {
        return ChatVerticalCaretOutcome::ConsumedUnchanged;
    }
    let Some(chat_rect) = chat_rect else {
        return ChatVerticalCaretOutcome::ConsumedUnchanged;
    };
    let offset = AIChatPlaceholder::from_editor_at(state, now_ms)
        .input_vertical_caret_offset(chat_rect, down);
    if let Some(offset) = offset {
        if extend {
            state.chat.input.drag_to(offset, now_ms);
        } else {
            state.chat.input.set_caret(offset, now_ms);
        }
        return ChatVerticalCaretOutcome::Moved;
    }
    ChatVerticalCaretOutcome::ConsumedUnchanged
}

/// Move the Studio Home composer caret by one visual line (including soft wraps).
pub fn home_vertical_caret(
    state: &mut EditorState,
    geometry: Option<&crate::widgets::home_surface::HomeInputGeometry>,
    viewport_w: f32,
    viewport_h: f32,
    down: bool,
    extend: bool,
    now_ms: u64,
) -> ChatVerticalCaretOutcome {
    if !state.editor_ui.home_composer_owns_keyboard() {
        return ChatVerticalCaretOutcome::NotFocused;
    }
    if state.editor_ui.home.input.composition().is_some() {
        return ChatVerticalCaretOutcome::ConsumedUnchanged;
    }
    let surface = crate::widgets::HomeSurface::for_editor_at(state, now_ms)
        .expect("visible Home owns keyboard");
    let offset = geometry
        .and_then(|g| g.vertical_caret_offset(&surface, viewport_w, viewport_h, down))
        .unwrap_or_else(|| surface.input_vertical_caret_offset(viewport_w, viewport_h, down));
    let home = &mut state.editor_ui.home;
    if extend {
        home.input.drag_to(offset, now_ms);
    } else {
        home.set_caret(offset, now_ms);
    }
    ChatVerticalCaretOutcome::Moved
}
