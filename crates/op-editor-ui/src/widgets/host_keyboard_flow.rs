//! Pure free-function keyboard ownership, delete/backspace/select-all, and
//! studio-home flows shared by `op-host-native` and `op-host-web`.

use op_editor_core::host_keyboard_transitions as kb_shared;
use op_editor_core::host_preset_name_draft as preset_name;
use op_editor_core::{AgentSettingsTab, EditorState};

use super::collab_ui;
use super::studio_home_flow as home_flow;

/// True when any visible Git panel text input holds focus.
pub fn git_any_input_focused(state: &EditorState) -> bool {
    let panel = &state.editor_ui.git_panel;
    if !panel.open || panel.loading {
        return false;
    }
    let main_focused = !panel.branch_picker_open
        && ((panel.commit_focused && !panel.author_prompt)
            || panel.remote_focused
            || panel.https_focused);
    let author_focused =
        panel.author_prompt && (panel.author_name_focused || panel.author_email_focused);
    let clone_focused = panel
        .clone_form
        .as_ref()
        .is_some_and(|form| form.focus.is_some());
    main_focused || panel.branch_create_focused || author_focused || clone_focused
}

/// True when a chrome text-input surface owns keyboard focus.
pub fn editor_input_active_shared(state: &EditorState, variables_search_active: bool) -> bool {
    let ui = &state.ui;
    let eui = &state.editor_ui;
    eui.home.visible
        || eui.comments.owns_keyboard()
        || eui.collab_join_input_active()
        || ui.layer_rename.is_some()
        || ui.text_editing.is_some()
        || ui.property_focus.is_some()
        || eui.effect_param_focus.is_some()
        || eui.variable_row_focus.is_some()
        || eui.variables_theme_rename_axis.is_some()
        || eui.variables_variant_rename_value.is_some()
        || eui.preset_name_input_active()
        || variables_search_active
        || eui.font_picker.open
        || eui.image_panel.search_open
        || eui.image_panel.generate_open
        || (eui.agent_settings_open && eui.agent_settings.focus.is_some())
        || eui.icon_picker.open
        || eui.prompt_center.open
        || eui.scene_template_center.input_active()
        || eui.chat_model_picker.open
        || eui.component_browser_open
        || state.chat.focused
        || git_any_input_focused(state)
}

/// True when a non-chat chrome input surface owns keyboard focus (clipboard /
/// shortcut routing).
pub fn non_chat_input_owns_keyboard_shared(
    state: &EditorState,
    preview_active: bool,
    include_home: bool,
    variables_search_active: bool,
) -> bool {
    let eui = &state.editor_ui;
    if (include_home && eui.home.visible)
        || preview_active
        || eui.comments.owns_keyboard()
        || eui.collab_join_input_active()
        || eui.font_picker.open
        || eui.image_panel.search_open
        || eui.image_panel.generate_open
        || variables_search_active
        || eui.preset_name_input_active()
        || eui.icon_picker.open
        || eui.prompt_center.open
        || eui.scene_template_center.input_active()
        || eui.component_browser_open
        || git_any_input_focused(state)
    {
        return true;
    }
    if state.chat.focused {
        state
            .active_text_input()
            .is_some_and(|active| !std::ptr::eq(active, &state.chat.input))
    } else {
        editor_input_active_shared(state, variables_search_active)
    }
}

/// Apply backspace across the shared variables / preset / property input chain.
/// Returns `Some(changed)` when one of these inputs claimed the key.
pub fn apply_common_backspace_tail(state: &mut EditorState, now_ms: u64) -> Option<bool> {
    if let Some(changed) = kb_shared::variables_search_backspace(state, now_ms) {
        return Some(changed);
    }
    if let Some(changed) = preset_name::preset_name_backspace(state, now_ms) {
        return Some(changed);
    }
    if state.editor_ui.variables_header_rename_active() {
        return Some(kb_shared::variables_header_backspace(state, now_ms));
    }
    if state.editor_ui.variable_row_focus.is_some() {
        return Some(kb_shared::variable_row_backspace(state, now_ms));
    }
    if state.ui.property_focus.is_some() || state.editor_ui.effect_param_focus.is_some() {
        return Some(kb_shared::property_input_backspace(state, now_ms));
    }
    None
}

/// Apply forward-delete across the comment popover, collab join field, and
/// open font picker. Returns `Some(dirty)` when one of them consumed the key.
pub fn apply_common_delete_forward_overlays(
    state: &mut EditorState,
    now_ms: u64,
    mut on_image_delete: impl FnMut(&mut EditorState) -> bool,
) -> Option<bool> {
    if let Some(changed) = op_editor_core::comment_ui::comment_delete_forward(state, now_ms) {
        return Some(changed);
    }
    if on_image_delete(state) {
        return Some(false);
    }
    if state.editor_ui.collab_join_input_active() {
        let changed =
            collab_ui::join_address_delete_forward(&mut state.editor_ui, now_ms).unwrap_or(false);
        if changed {
            return Some(true);
        }
    }
    if state.editor_ui.font_picker.open {
        return Some(false);
    }
    None
}

/// Apply icon-picker or component-browser search text insertion.
/// Returns `true` when consumed (caller marks dirty).
pub fn apply_picker_search_text_char(state: &mut EditorState, c: char) -> bool {
    if state.editor_ui.icon_picker.open && !c.is_control() {
        if state.editor_ui.icon_picker_select_all {
            state.editor_ui.icon_picker_search.clear();
            state.editor_ui.icon_picker_select_all = false;
            state.editor_ui.icon_picker.hover = None;
            state.editor_ui.icon_picker.pressed = None;
        }
        state.editor_ui.icon_picker_search.push(c);
        state.editor_ui.icon_picker.hover = None;
        state.editor_ui.icon_picker.pressed = None;
        state.editor_ui.icon_picker.scroll.offset = 0.0;
        return true;
    }
    if state.editor_ui.component_browser_open && !c.is_control() {
        if state.editor_ui.component_browser_select_all {
            state.editor_ui.component_browser_search.clear();
            state.editor_ui.component_browser_select_all = false;
        }
        state.editor_ui.component_browser_search.push(c);
        return true;
    }
    false
}

/// Which focused variables/property input should handle Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnterFocusCommit {
    BlurredVariablesSearch,
    VariablesHeader,
    VariableRow,
    EffectParam,
    Property,
}

/// Classify the active variables/property Enter commit target (handling
/// variables search blur directly).
pub fn classify_enter_focus_commit(state: &mut EditorState) -> Option<EnterFocusCommit> {
    if state.editor_ui.blur_variables_search() {
        return Some(EnterFocusCommit::BlurredVariablesSearch);
    }
    if state.editor_ui.variables_header_rename_active() {
        return Some(EnterFocusCommit::VariablesHeader);
    }
    if state.editor_ui.variable_row_focus.is_some() {
        return Some(EnterFocusCommit::VariableRow);
    }
    if state.editor_ui.effect_param_focus.is_some() {
        return Some(EnterFocusCommit::EffectParam);
    }
    if state.ui.property_focus.is_some() {
        return Some(EnterFocusCommit::Property);
    }
    None
}

/// Apply Select-All inside collab join or agent settings inputs.
/// Returns `Some(dirty)` when one of them claimed Cmd/Ctrl+A.
pub fn apply_common_input_select_all(
    state: &mut EditorState,
    now_ms: u64,
    mut on_image_select_all: impl FnMut(&mut EditorState) -> bool,
) -> Option<bool> {
    if state.editor_ui.collab_join_input_active() {
        let dirty = collab_ui::join_address_select_all(&mut state.editor_ui, now_ms) == Some(true);
        return Some(dirty);
    }
    if on_image_select_all(state) {
        return Some(false);
    }
    if state.editor_ui.agent_settings.focus.is_some() {
        state.editor_ui.settings_input.select_all();
        state.editor_ui.settings_input.touch(now_ms);
        return Some(true);
    }
    None
}

/// Finalize entering the generation workspace for a Studio Home template draft.
/// Returns `true` when the host should queue a draft-refine chat turn.
pub fn finish_home_template_draft_entry(
    state: &mut EditorState,
    template_id: &'static str,
    now_ms: u64,
) -> bool {
    let (refine_now, brief) =
        home_flow::enter_workspace_for_template_draft(state, template_id, now_ms);
    if !refine_now {
        home_flow::note_draft_awaiting_model(state, template_id, &brief);
    }
    refine_now
}

/// Shared workspace draft-action trigger: returns `true` when the host should
/// queue a draft-refine chat turn, otherwise opens Agent Settings on Agents.
pub fn run_workspace_draft_action_shared(state: &mut EditorState) -> bool {
    if state.has_usable_chat_agent() {
        true
    } else {
        state.editor_ui.agent_settings_open = true;
        state.editor_ui.agent_settings.tab = AgentSettingsTab::Agents;
        false
    }
}
