//! Shared VariablesPanel row-cell press helpers for native and web hosts.
//!
//! Single-sources variable lookup by unfiltered index, variant-column
//! `(axis, value)` resolution, `scalar_for_axis_value`, `hex_7`, inline input
//! seeding, boolean toggling, color-picker opening, rename, and delete.

use jian_ops_schema::variable::{VariableKind, VariableScalar, VariableValue};
use op_editor_core::editor_ui_state::VariableRowFocus;
use op_editor_core::EditorState;

/// `(name, kind)` of the variable at unfiltered index `idx` in `doc.variables`.
pub fn variable_at(state: &EditorState, idx: usize) -> Option<(String, VariableKind)> {
    state
        .doc
        .variables
        .as_ref()?
        .iter()
        .nth(idx)
        .map(|(name, def)| (name.clone(), def.kind.clone()))
}

/// `(axis, value)` pair for variant column `variant` of the first declared
/// theme axis, if any.
pub fn axis_value_for_variant(state: &EditorState, variant: usize) -> Option<(String, String)> {
    let (axis, values) = state.doc.themes.as_ref()?.iter().next()?;
    let value = values.get(variant)?;
    Some((axis.clone(), value.clone()))
}

/// Scalar shown in one variant column: exact `(axis, value)` match, else
/// untagged entry, else first entry (TS `getValueForTheme`).
pub fn scalar_for_axis_value(
    value: &VariableValue,
    axis: &str,
    theme_value: &str,
) -> Option<VariableScalar> {
    match value {
        VariableValue::Scalar(scalar) => Some(scalar.clone()),
        VariableValue::Themed(entries) => entries
            .iter()
            .find(|entry| {
                entry
                    .theme
                    .as_ref()
                    .and_then(|theme| theme.get(axis))
                    .is_some_and(|v| v == theme_value)
            })
            .or_else(|| entries.iter().find(|entry| entry.theme.is_none()))
            .or_else(|| entries.first())
            .map(|entry| entry.value.clone()),
    }
}

/// First 7 chars of a `#rrggbb(aa)` hex string (`#000000` fallback).
pub fn hex_7(hex: &str) -> String {
    match hex.get(..7) {
        Some(prefix) if hex.starts_with('#') => prefix.to_string(),
        _ => "#000000".to_string(),
    }
}

/// Seed `variable_row_input` + legacy mirrored draft/caret fields and set
/// `variable_row_focus`.
pub fn seed_variable_row_input(
    state: &mut EditorState,
    text: String,
    select_all: bool,
    focus: VariableRowFocus,
    now_ms: u64,
) {
    state.editor_ui.variable_row_input.set_text(text.clone());
    if select_all {
        state.editor_ui.variable_row_input.select_all();
    }
    state.editor_ui.variable_row_input.touch(now_ms);
    state.ui.property_input_draft = text;
    state.ui.property_caret_pos = state.editor_ui.variable_row_input.caret();
    state.ui.property_draft_select_all = select_all;
    state.ui.property_caret_anchor_ms = now_ms;
    state.editor_ui.variable_row_focus = Some(focus);
}

/// Check 400 ms double-click on a variable name pill and start inline rename
/// when triggered (invoking `commit_focus` before seeding).
pub fn press_name_cell(
    state: &mut EditorState,
    idx: usize,
    now_ms: u64,
    commit_focus: impl FnOnce(&mut EditorState),
) {
    let is_double = matches!(
        state.editor_ui.last_variable_name_click,
        Some((prev, t)) if prev == idx && now_ms.saturating_sub(t) < 400
    );
    state.editor_ui.last_variable_name_click = Some((idx, now_ms));
    op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
    if !is_double {
        return;
    }
    let Some((name, _)) = variable_at(state, idx) else {
        return;
    };
    commit_focus(state);
    seed_variable_row_input(state, name, false, VariableRowFocus::Name(idx), now_ms);
    state.editor_ui.last_variable_name_click = None;
}

/// Handle a variant-targeted color swatch press (#19).
pub fn press_color_swatch(
    state: &mut EditorState,
    idx: usize,
    variant: usize,
    x: f32,
    y: f32,
    commit_focus: impl FnOnce(&mut EditorState),
) {
    let Some((name, _)) = variable_at(state, idx) else {
        return;
    };
    commit_focus(state);
    if let Some((axis, value)) = axis_value_for_variant(state, variant) {
        let _ = state.open_color_picker_for_variable_theme_at(name, axis, value, x, y);
    } else {
        let _ = state.open_color_picker_for_variable_at(name, x, y);
    }
    op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
}

/// Handle row-body press: Color opens picker, Boolean toggles with undo,
/// Number/String seed inline row draft.
pub fn press_row(
    state: &mut EditorState,
    idx: usize,
    x: f32,
    y: f32,
    now_ms: u64,
    commit_property_focus: impl FnOnce(&mut EditorState),
    commit_row_focus: impl FnOnce(&mut EditorState),
) {
    let Some((name, kind)) = variable_at(state, idx) else {
        return;
    };
    match kind {
        VariableKind::Color => {
            commit_property_focus(state);
            let _ = state.open_color_picker_for_variable_at(name, x, y);
        }
        VariableKind::Boolean => {
            let current = state
                .resolve_variable(&name)
                .and_then(|s| match s {
                    VariableScalar::Bool(b) => Some(*b),
                    _ => None,
                })
                .unwrap_or(false);
            commit_property_focus(state);
            let snap = state.snapshot_for_history();
            if state.set_variable_boolean(&name, !current) {
                state.history_push_past(snap);
            }
        }
        VariableKind::Number | VariableKind::String => {
            commit_property_focus(state);
            commit_row_focus(state);
            let resolved = state.resolve_variable(&name).cloned();
            let draft = match (&kind, &resolved) {
                (VariableKind::Number, Some(VariableScalar::Num(n))) => format!("{n}"),
                (VariableKind::String, Some(VariableScalar::Str(s))) => s.clone(),
                _ => String::new(),
            };
            let focus = match kind {
                VariableKind::Number => VariableRowFocus::Number(idx),
                VariableKind::String => VariableRowFocus::String(idx),
                _ => return,
            };
            seed_variable_row_input(state, draft, false, focus, now_ms);
        }
    }
    op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
}

/// Handle a variant value-cell press (inline hex, themed boolean toggle, or
/// themed number/string draft).
pub fn press_value_cell(
    state: &mut EditorState,
    idx: usize,
    variant: usize,
    point: crate::Point2D,
    now_ms: u64,
    commit_property_focus: impl FnOnce(&mut EditorState),
    commit_row_focus: impl FnOnce(&mut EditorState),
) {
    let Some((name, kind)) = variable_at(state, idx) else {
        return;
    };
    match kind {
        VariableKind::Color => {
            commit_property_focus(state);
            commit_row_focus(state);
            let scalar = axis_value_for_variant(state, variant)
                .and_then(|(axis, value)| {
                    state
                        .find_variable(&name)
                        .and_then(|def| scalar_for_axis_value(&def.value, &axis, &value))
                })
                .or_else(|| state.resolve_variable(&name).cloned());
            let hex = match scalar {
                Some(VariableScalar::Str(hex)) => hex_7(&hex),
                _ => "#000000".to_string(),
            };
            seed_variable_row_input(
                state,
                hex,
                false,
                VariableRowFocus::ColorCell { row: idx, variant },
                now_ms,
            );
            op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
        }
        VariableKind::Boolean => {
            if let Some((axis, value)) = axis_value_for_variant(state, variant) {
                let current = state
                    .find_variable(&name)
                    .and_then(|def| scalar_for_axis_value(&def.value, &axis, &value))
                    .and_then(|s| match s {
                        VariableScalar::Bool(b) => Some(b),
                        _ => None,
                    })
                    .unwrap_or(false);
                commit_property_focus(state);
                let snap = state.snapshot_for_history();
                if state.set_variable_boolean_for_theme(&name, &axis, &value, !current) {
                    state.history_push_past(snap);
                }
                op_editor_core::host_variables_transitions::close_variable_menus(
                    &mut state.editor_ui,
                );
                return;
            }
            press_row(
                state,
                idx,
                point.x,
                point.y,
                now_ms,
                commit_property_focus,
                commit_row_focus,
            );
        }
        VariableKind::Number | VariableKind::String => {
            commit_property_focus(state);
            commit_row_focus(state);
            let scalar = axis_value_for_variant(state, variant)
                .and_then(|(axis, value)| {
                    state
                        .find_variable(&name)
                        .and_then(|def| scalar_for_axis_value(&def.value, &axis, &value))
                })
                .or_else(|| state.resolve_variable(&name).cloned());
            let draft = match (&kind, &scalar) {
                (VariableKind::Number, Some(VariableScalar::Num(n))) => format!("{n}"),
                (VariableKind::String, Some(VariableScalar::Str(s))) => s.clone(),
                _ => String::new(),
            };
            let focus = match kind {
                VariableKind::Number => VariableRowFocus::NumberCell { row: idx, variant },
                VariableKind::String => VariableRowFocus::StringCell { row: idx, variant },
                _ => return,
            };
            seed_variable_row_input(state, draft, false, focus, now_ms);
            op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
        }
    }
}

/// Toggle the row overflow menu after committing any active focus.
pub fn toggle_row_menu(
    state: &mut EditorState,
    idx: usize,
    commit_all_focus: impl FnOnce(&mut EditorState),
) {
    commit_all_focus(state);
    let was_open = state.editor_ui.variables_row_menu == Some(idx);
    op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
    state.editor_ui.variables_row_menu = if was_open { None } else { Some(idx) };
}

/// Start row-menu Rename (select-all seeded name draft).
pub fn start_row_rename(
    state: &mut EditorState,
    idx: usize,
    now_ms: u64,
    commit_all_focus: impl FnOnce(&mut EditorState),
) {
    let Some((name, _)) = variable_at(state, idx) else {
        op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
        return;
    };
    commit_all_focus(state);
    seed_variable_row_input(state, name, true, VariableRowFocus::Name(idx), now_ms);
    op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
}

/// Delete a variable row under a single history snapshot.
pub fn delete_row(
    state: &mut EditorState,
    idx: usize,
    commit_focus: impl FnOnce(&mut EditorState),
) {
    let Some((name, _)) = variable_at(state, idx) else {
        op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
        return;
    };
    commit_focus(state);
    state.editor_ui.variable_row_focus = None;
    let snap = state.snapshot_for_history();
    if state.delete_variable(&name) {
        state.history_push_past(snap);
    }
    op_editor_core::host_variables_transitions::close_variable_menus(&mut state.editor_ui);
}
