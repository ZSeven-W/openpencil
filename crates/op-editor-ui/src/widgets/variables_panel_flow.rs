//! Shared floating VariablesPanel press classification & dispatch flow.
//!
//! Extracted out of `op-host-native` / `op-host-web` `widget_host` so both
//! hosts (and Wave 5b's `jian-kit` panel migration) share one single-sourced
//! transition table instead of duplicating ~110 lines of match arms.

use jian_ops_schema::variable::{VariableKind, VariableScalar};
use op_editor_core::host_variables_transitions as vars_flow;
use op_editor_core::EditorState;

use crate::widgets::variables_panel::{VariablesPanelHit, VariablesResizeEdge};

/// Whether `hit` mutates document variables or theme axes (and therefore must
/// be gated by the active collaboration policy before running).
pub fn is_edit_intent(hit: &VariablesPanelHit) -> bool {
    matches!(
        hit,
        VariablesPanelHit::RowMenuRename(_)
            | VariablesPanelHit::RowMenuDelete(_)
            | VariablesPanelHit::ColorSwatch { .. }
            | VariablesPanelHit::ThemeMenuRename(_)
            | VariablesPanelHit::ThemeMenuDelete(_)
            | VariablesPanelHit::AddTheme
            | VariablesPanelHit::AddVariant
            | VariablesPanelHit::VariantMenuRename(_)
            | VariablesPanelHit::VariantMenuDelete(_)
            | VariablesPanelHit::AddVariableColor
            | VariablesPanelHit::AddVariableNumber
            | VariablesPanelHit::AddVariableString
            | VariablesPanelHit::NameCell(_)
            | VariablesPanelHit::ValueCell { .. }
            | VariablesPanelHit::Row(_)
    )
}

/// Host-side follow-up required after [`apply_hit`] handles the pure
/// `EditorState` transition.
#[derive(Debug, Clone, PartialEq)]
pub enum VariablesPanelDispatch {
    /// Transition completed in-place; host only needs to repaint.
    Handled,
    /// Host arms a resize drag on the given panel edge.
    StartResize(VariablesResizeEdge),
    StartColumnDrag,
    /// Host toggles the row overflow menu.
    ToggleRowMenu(usize),
    /// Host enters inline row-name rename mode.
    StartRowRename(usize),
    /// Host deletes the variable row.
    DeleteRow(usize),
    /// Host opens the color picker anchored at the clicked swatch.
    PressColorSwatch {
        row: usize,
        variant: usize,
    },
    /// Host creates a new variable (gated by collab + history).
    AddVariable {
        base: &'static str,
        kind: VariableKind,
        default: VariableScalar,
    },
    /// Host handles a click on a variable name cell.
    PressNameCell(usize),
    /// Host handles a click on a variable value cell.
    PressValueCell {
        row: usize,
        variant: usize,
    },
    /// Host handles a click on a variable row body.
    PressRow(usize),
}

/// Apply the pure `EditorState` transition for a [`VariablesPanelHit`] and
/// return any host-specific follow-up action.
pub fn apply_hit(
    state: &mut EditorState,
    hit: VariablesPanelHit,
    now_ms: u64,
) -> VariablesPanelDispatch {
    match hit {
        VariablesPanelHit::Resize(edge) => VariablesPanelDispatch::StartResize(edge),
        VariablesPanelHit::ColumnScrollbar => {
            vars_flow::close_variable_menus(&mut state.editor_ui);
            VariablesPanelDispatch::StartColumnDrag
        }
        VariablesPanelHit::SearchBox => {
            state.editor_ui.variables_search_focus = true;
            state.ui.property_caret_anchor_ms = now_ms;
            vars_flow::close_variable_menus(&mut state.editor_ui);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::RowMenuToggle(idx) => VariablesPanelDispatch::ToggleRowMenu(idx),
        VariablesPanelHit::RowMenuRename(idx) => VariablesPanelDispatch::StartRowRename(idx),
        VariablesPanelHit::RowMenuDelete(idx) => VariablesPanelDispatch::DeleteRow(idx),
        VariablesPanelHit::ColorSwatch { row, variant } => {
            VariablesPanelDispatch::PressColorSwatch { row, variant }
        }
        VariablesPanelHit::Close => {
            state.editor_ui.variables_panel_open = false;
            state.editor_ui.variables_panel_hover = None;
            vars_flow::close_variable_menus(&mut state.editor_ui);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::ThemeTab(axis) => {
            vars_flow::select_variable_axis(state, axis);
            state.editor_ui.variables_scroll_x = 0.0;
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::ToggleThemeMenu(axis) => {
            vars_flow::toggle_theme_menu(&mut state.editor_ui, axis);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::ThemeMenuRename(axis) => {
            vars_flow::start_theme_rename(state, axis, now_ms);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::ThemeMenuDelete(axis) => {
            vars_flow::delete_theme_axis(state, axis);
            state.editor_ui.variables_scroll_x = 0.0;
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::AddTheme => {
            vars_flow::add_variable_theme(state);
            state.editor_ui.variables_scroll_x = 0.0;
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::TogglePresetMenu => {
            vars_flow::toggle_preset_menu(&mut state.editor_ui);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::AddVariant => {
            vars_flow::add_variable_variant(state);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::ToggleVariantMenu(value) => {
            vars_flow::toggle_variant_menu(&mut state.editor_ui, value);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::VariantMenuRename(value) => {
            vars_flow::start_variant_rename(state, value, now_ms);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::VariantMenuDelete(value) => {
            vars_flow::delete_variant_value(state, value);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::ToggleAddVariableMenu => {
            vars_flow::toggle_add_variable_menu(&mut state.editor_ui);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::AddVariableColor => VariablesPanelDispatch::AddVariable {
            base: "color",
            kind: VariableKind::Color,
            default: VariableScalar::Str("#000000".into()),
        },
        VariablesPanelHit::AddVariableNumber => VariablesPanelDispatch::AddVariable {
            base: "number",
            kind: VariableKind::Number,
            default: VariableScalar::Num(0.0),
        },
        VariablesPanelHit::AddVariableString => VariablesPanelDispatch::AddVariable {
            base: "string",
            kind: VariableKind::String,
            default: VariableScalar::Str("string".into()),
        },
        VariablesPanelHit::NameCell(idx) => VariablesPanelDispatch::PressNameCell(idx),
        VariablesPanelHit::ValueCell { row, variant } => {
            VariablesPanelDispatch::PressValueCell { row, variant }
        }
        VariablesPanelHit::Row(idx) => VariablesPanelDispatch::PressRow(idx),
        VariablesPanelHit::AxisChip(idx) => {
            vars_flow::toggle_variable_axis(state, idx);
            VariablesPanelDispatch::Handled
        }
        VariablesPanelHit::AxisDropdownItem { axis, value } => {
            vars_flow::select_axis_value(state, &axis, &value);
            VariablesPanelDispatch::Handled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_intent_distinguishes_mutating_and_navigation_hits() {
        assert!(is_edit_intent(&VariablesPanelHit::AddTheme));
        assert!(is_edit_intent(&VariablesPanelHit::AddVariableColor));
        assert!(!is_edit_intent(&VariablesPanelHit::Close));
        assert!(!is_edit_intent(&VariablesPanelHit::SearchBox));
        assert!(!is_edit_intent(&VariablesPanelHit::TogglePresetMenu));
    }

    #[test]
    fn apply_hit_closes_panel_and_focuses_search() {
        let mut state = EditorState::starter();
        state.editor_ui.variables_panel_open = true;
        assert_eq!(
            apply_hit(&mut state, VariablesPanelHit::SearchBox, 42),
            VariablesPanelDispatch::Handled
        );
        assert!(state.editor_ui.variables_search_focus);
        assert_eq!(state.ui.property_caret_anchor_ms, 42);

        assert_eq!(
            apply_hit(&mut state, VariablesPanelHit::Close, 50),
            VariablesPanelDispatch::Handled
        );
        assert!(!state.editor_ui.variables_panel_open);
    }
}
