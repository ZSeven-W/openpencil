//! Shared Escape-key overlay-dismiss cascade rungs.
//!
//! Both `op-host-native/src/widget_host/keyboard_escape.rs` and
//! `op-host-web/src/widget_host/keyboard_escape.rs` walk nearly identical
//! sequences of one-layer-per-press Escape checks while keeping host-specific
//! ordering around preview, pen authoring, Git forms, and touch sheets.
//! Each helper here groups a contiguous host-agnostic rung sequence and
//! returns `true` if a single layer was dismissed (caller marks dirty and
//! returns `true`).

use op_editor_core::host_escape_transitions as escape;
use op_editor_core::EditorState;

/// Dismiss Scene Template Center or Prompt Center (one layer per press).
pub fn escape_template_and_prompt_centers(state: &mut EditorState) -> bool {
    state.editor_ui.escape_scene_template_center() || state.editor_ui.escape_prompt_center()
}

/// Blur the variables search box or close the variables row menu.
pub fn escape_variables_search_or_row_menu(state: &mut EditorState) -> bool {
    state.editor_ui.blur_variables_search() || state.editor_ui.escape_variables_row_menu()
}

/// Dismiss top-bar dropdown menus, layer context menu, inline layer rename,
/// or live canvas text edit (one layer per press).
pub fn escape_menus_and_inline_edits(state: &mut EditorState) -> bool {
    state.editor_ui.escape_file_menu()
        || state.editor_ui.escape_export_quick_menu()
        || state.editor_ui.slides_panel.close_export_menu()
        || state.editor_ui.escape_layer_context_menu()
        || state.rename_cancel()
        || state.text_edit_commit()
}

/// Dismiss inline property-panel expanders and compact pickers: corner radius
/// expand, effects "+" picker, and compositing blend-mode picker.
pub fn escape_property_inline_popovers(state: &mut EditorState) -> bool {
    if state.editor_ui.close_corner_expand() || state.editor_ui.escape_effect_add_picker() {
        return true;
    }
    if state.editor_ui.compositing_picker.open {
        state.editor_ui.close_compositing_picker();
        return true;
    }
    false
}

/// Dismiss effect-parameter or property-input focus (one layer per press).
pub fn escape_property_and_effect_focus(state: &mut EditorState) -> bool {
    escape::escape_effect_param_focus(state) || escape::escape_property_focus(state)
}

/// Dismiss floating picker overlays: locale picker, shape picker, icon picker.
pub fn escape_picker_overlays(state: &mut EditorState) -> bool {
    state.editor_ui.escape_locale_picker()
        || state.editor_ui.escape_shape_picker()
        || state.editor_ui.escape_icon_picker()
}

/// Dismiss lower property-inspector popovers in strict reverse paint order:
/// instance component picker, colour-variable picker, fill-type picker,
/// interactions dropdown, and image-fill popover.
pub fn escape_inspector_popovers(state: &mut EditorState) -> bool {
    if state.editor_ui.escape_instance_component_picker() {
        return true;
    }
    if state
        .editor_ui
        .property_color_variable_picker_open
        .is_some()
    {
        state.editor_ui.close_color_variable_picker();
        return true;
    }
    if state.editor_ui.escape_fill_type_picker() {
        return true;
    }
    if state.editor_ui.interaction_menu_open {
        state.editor_ui.close_interaction_menu();
        return true;
    }
    state.editor_ui.escape_image_fill_popover()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_popovers_peel_one_layer_per_escape() {
        let mut state = EditorState::starter();
        state.editor_ui.interaction_menu_open = true;
        state.editor_ui.image_fill_popover_open = true;

        assert!(escape_inspector_popovers(&mut state));
        assert!(!state.editor_ui.interaction_menu_open);
        assert!(state.editor_ui.image_fill_popover_open);

        assert!(escape_inspector_popovers(&mut state));
        assert!(!state.editor_ui.image_fill_popover_open);
        assert!(!escape_inspector_popovers(&mut state));
    }

    #[test]
    fn menus_and_inline_edits_peel_file_menu_before_quick_menu() {
        let mut state = EditorState::starter();
        state.editor_ui.file_menu_open = true;
        state.editor_ui.export_quick_menu_open = true;

        assert!(escape_menus_and_inline_edits(&mut state));
        assert!(!state.editor_ui.file_menu_open);
        assert!(state.editor_ui.export_quick_menu_open);

        assert!(escape_menus_and_inline_edits(&mut state));
        assert!(!state.editor_ui.export_quick_menu_open);
    }
}
