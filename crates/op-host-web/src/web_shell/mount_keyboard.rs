//! Keyboard listener registration for the pure-Rust `wgpu` web mount.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use web_sys::KeyboardEvent;

use super::inner::ShellInner;
use crate::listener::{add_listener, now_ms_perf, now_unix_secs, Listener};

pub(super) fn register_keyboard_listeners(
    inner: &Rc<RefCell<ShellInner>>,
    win_target: &web_sys::EventTarget,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    {
        let inner = Rc::clone(inner);
        add_listener::<KeyboardEvent, _, _>(win_target, "keydown", listeners, move |evt| {
            use op_editor_core::ReorderDirection;
            if evt.is_composing() {
                return;
            }
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            b.host.set_clocks(now_ms_perf(), now_unix_secs());
            let key = evt.key();
            let starts_space_pan = evt.code() == "Space"
                && !evt.repeat()
                && !evt.meta_key()
                && !evt.ctrl_key()
                && !evt.alt_key();
            let is_mod = evt.meta_key() || evt.ctrl_key();
            let shift = evt.shift_key();
            let nudge = if shift { 10.0 } else { 1.0 };
            let image_popover_open = {
                let panel = &b.host.editor_state().editor_ui.image_panel;
                panel.search_open || panel.generate_open
            };
            let prompt_center_open = b.host.editor_state().editor_ui.prompt_center.open;
            let preview_active = b.host.is_preview_active();
            let mut consumed = false;
            if starts_space_pan && b.host.can_space_pan() {
                b.host.set_space_pan(true);
                evt.prevent_default();
                if preview_active {
                    return;
                }
            }
            match key.as_str() {
                "Backspace" if !is_mod => consumed = b.host.apply_backspace(),
                "Delete" if !is_mod => consumed = b.host.apply_delete(),
                "Enter" if !is_mod => consumed = b.host.apply_send(),
                "Escape" if !is_mod => {
                    if preview_active {
                        b.host.exit_preview(0.0, 0.0);
                        consumed = true;
                    } else {
                        consumed = b.host.apply_escape();
                    }
                }
                "Tab" if !is_mod && preview_active => {
                    consumed = b.host.apply_preview_focus(shift);
                    if consumed {
                        evt.prevent_default();
                    }
                }
                "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Home" | "End"
                    if !is_mod && preview_active =>
                {
                    consumed = b.host.apply_preview_key(key.as_str(), shift);
                    if consumed {
                        evt.prevent_default();
                    }
                }
                "ArrowUp" | "ArrowDown" if !is_mod && prompt_center_open => consumed = true,
                "ArrowLeft" | "ArrowRight" if is_mod && prompt_center_open => consumed = true,
                "ArrowUp" if !is_mod && image_popover_open => consumed = true,
                "ArrowDown" if !is_mod && image_popover_open => consumed = true,
                "ArrowUp" if !is_mod => {
                    consumed = b.host.apply_home_vertical_caret(false, shift)
                        || b.host.apply_text_edit_vertical(false)
                        || b.host.apply_chat_input_vertical_caret(false, shift)
                        || b.host.apply_slides_step(false)
                        || b.host.apply_nudge(0.0, -nudge)
                }
                "ArrowDown" if !is_mod => {
                    consumed = b.host.apply_home_vertical_caret(true, shift)
                        || b.host.apply_text_edit_vertical(true)
                        || b.host.apply_chat_input_vertical_caret(true, shift)
                        || b.host.apply_slides_step(true)
                        || b.host.apply_nudge(0.0, nudge)
                }
                "ArrowLeft" if is_mod && image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(false, shift)
                }
                "ArrowRight" if is_mod && image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(true, shift)
                }
                "Home" if image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(false, shift)
                }
                "End" if image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(true, shift)
                }
                "ArrowLeft" if is_mod => consumed = b.host.apply_text_edit_line_edge(false),
                "ArrowRight" if is_mod => consumed = b.host.apply_text_edit_line_edge(true),
                "ArrowLeft" if !is_mod => {
                    consumed = b.host.apply_home_caret(false, shift)
                        || b.host.apply_prompt_center_caret(false, shift)
                        || b.host.apply_image_panel_caret(false, shift)
                        || b.host.apply_settings_caret(false)
                        || b.host.apply_chat_model_picker_caret(false)
                        || b.host.apply_chat_input_caret(false, shift)
                        || b.host.apply_rename_caret(false)
                        || b.host.apply_text_edit_caret(false)
                        || b.host.apply_property_caret(false)
                        || b.host.apply_workspace_step_board(false)
                        || b.host.apply_nudge(-nudge, 0.0);
                }
                "ArrowRight" if !is_mod => {
                    consumed = b.host.apply_home_caret(true, shift)
                        || b.host.apply_prompt_center_caret(true, shift)
                        || b.host.apply_image_panel_caret(true, shift)
                        || b.host.apply_settings_caret(true)
                        || b.host.apply_chat_model_picker_caret(true)
                        || b.host.apply_chat_input_caret(true, shift)
                        || b.host.apply_rename_caret(true)
                        || b.host.apply_text_edit_caret(true)
                        || b.host.apply_property_caret(true)
                        || b.host.apply_workspace_step_board(true)
                        || b.host.apply_nudge(nudge, 0.0);
                }
                "[" if !is_mod && !b.host.input_active() => {
                    consumed = b.host.apply_reorder(ReorderDirection::Down)
                }
                "]" if !is_mod && !b.host.input_active() => {
                    consumed = b.host.apply_reorder(ReorderDirection::Up)
                }
                "F" | "f" | "H" | "h" | "K" | "k"
                    if is_mod
                        && shift
                        && !evt.alt_key()
                        && !image_popover_open
                        && !prompt_center_open =>
                {
                    consumed =
                        b.host
                            .apply_keydown_shortcut(key.as_str(), is_mod, shift, evt.alt_key())
                }
                "d" | "D" if is_mod && !shift && !image_popover_open && !prompt_center_open => {
                    consumed = b.host.apply_duplicate()
                }
                "t" | "T" if is_mod && !shift && !image_popover_open && !prompt_center_open => {
                    consumed = b.host.apply_new_chat_tab()
                }
                "a" | "A" if is_mod && !shift => consumed = b.host.apply_select_all(),
                "c" | "C" if is_mod && !shift => consumed = b.host.apply_copy(),
                "x" | "X" if is_mod && !shift => consumed = b.host.apply_cut(),
                "v" | "V" if is_mod && !shift => {}
                _ if is_mod && prompt_center_open => consumed = true,
                "z" | "Z" if is_mod && !image_popover_open => {
                    consumed = if shift {
                        crate::collab_sync::reject_redo(b.host.editor_state_mut())
                            || b.host.apply_redo()
                    } else {
                        crate::collab_sync::request_undo(b.host.editor_state_mut())
                            || b.host.apply_undo()
                    };
                }
                "y" | "Y" if is_mod && !shift && !image_popover_open => {
                    consumed = crate::collab_sync::reject_redo(b.host.editor_state_mut())
                        || b.host.apply_redo()
                }
                "s" | "S" if is_mod && !shift => {
                    if b.host.editor_state().editor_ui.embed == op_editor_core::EmbedHost::VsCode {
                        crate::web_clipboard::post_save_to_parent();
                    }
                    consumed = true;
                }
                _ if is_mod && image_popover_open => consumed = true,
                _ => {
                    if preview_active && !is_mod {
                        let mut chars = key.chars();
                        if let (Some(c), None) = (chars.next(), chars.next()) {
                            if !c.is_control() && b.host.apply_preview_text(&c.to_string()) {
                                consumed = true;
                            }
                        }
                        if !consumed {
                            consumed = b.host.apply_preview_key(key.as_str(), shift);
                        }
                    }
                    if !consumed && !is_mod {
                        if !evt.alt_key() && b.host.apply_tool_shortcut(key.as_str()) {
                            consumed = true;
                        } else if crate::event::ime::keydown_should_insert_text(
                            b.ime.as_ref().is_some_and(|ime| ime.owns_dom_focus()),
                        ) {
                            let mut chars = key.chars();
                            if let (Some(c), None) = (chars.next(), chars.next()) {
                                if !c.is_control() && b.host.apply_text(c) {
                                    consumed = true;
                                }
                            }
                        }
                    }
                }
            }
            if consumed {
                evt.prevent_default();
                crate::repaint_coalescer::request();
            }
            drop(b);
            crate::studio_web::drain_home_replace_confirm(&inner);
            crate::web_chat::drain_chat_flags(&inner);
            crate::web_image_panel::drain_image_jobs(&inner);
            crate::web_builtin_model_discovery::drain_pending_builtin_model_discovery(&inner);
            crate::studio_web::ensure_workspace_pump(&inner);
        })?;
    }

    {
        let inner = Rc::clone(inner);
        add_listener::<KeyboardEvent, _, _>(win_target, "keyup", listeners, move |evt| {
            if evt.code() != "Space" {
                return;
            }
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            b.host.set_space_pan(false);
            evt.prevent_default();
        })?;
    }

    Ok(())
}
