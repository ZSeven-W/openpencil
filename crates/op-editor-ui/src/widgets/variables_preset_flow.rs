//! Shared theme-preset dropdown geometry, hover, and state transitions.
//!
//! Single-sources the preset-menu anchor calculation, hover mapping,
//! save/load/delete/import/export transitions, and Enter/Escape draft commits
//! that were previously duplicated across `op-host-native` and `op-host-web`.

use op_editor_core::editor_ui_state::ThemePresetIo;
use op_editor_core::variables_panel_state::PresetMenuButton;
use op_editor_core::EditorState;

use crate::widgets::{PresetMenuHit, ThemePresetMenu};
use crate::{Point2D, Rect};

/// Map a press hit inside the preset dropdown to the persistent hover-row enum
/// (`Blank` clears hover).
pub fn preset_hit_to_button(hit: PresetMenuHit) -> Option<PresetMenuButton> {
    match hit {
        PresetMenuHit::SaveCurrent => Some(PresetMenuButton::SaveCurrent),
        PresetMenuHit::NameInput => Some(PresetMenuButton::NameInput),
        PresetMenuHit::Load(i) => Some(PresetMenuButton::Load(i)),
        PresetMenuHit::Delete(i) => Some(PresetMenuButton::Delete(i)),
        PresetMenuHit::Import => Some(PresetMenuButton::Import),
        PresetMenuHit::Export => Some(PresetMenuButton::Export),
        PresetMenuHit::Blank => None,
    }
}

/// Theme-axis tab labels as the variables panel paints them (doc axes plus the
/// implicit `"Theme-1"` tab when variables exist without declared axes).
pub fn panel_theme_tab_labels(state: &EditorState) -> Vec<String> {
    let doc = &state.doc;
    let mut axes: Vec<String> = doc
        .themes
        .as_ref()
        .map(|themes| themes.keys().cloned().collect())
        .unwrap_or_default();
    let has_rows = doc.variables.as_ref().is_some_and(|vars| !vars.is_empty());
    if axes.is_empty() && has_rows {
        axes.push("Theme-1".to_string());
    }
    axes
}

/// Anchor rectangle of the variables panel's preset trigger button.
pub fn preset_anchor_rect(state: &EditorState, panel_rect: Rect) -> Rect {
    let renaming = state.editor_ui.variables_theme_rename_axis.as_deref();
    let draft = &state.ui.property_input_draft;
    let mut x = panel_rect.origin.x + 16.0;
    for label in panel_theme_tab_labels(state) {
        x += if renaming == Some(label.as_str()) {
            (panel_label_width(draft, 13.0) + 28.0).max(96.0) + 4.0
        } else {
            panel_label_width(&label, 13.0) + 24.0
        };
    }
    let add_theme_x = x + 6.0;
    Rect {
        origin: Point2D::new(add_theme_x + 28.0 + 8.0, panel_rect.origin.y + 6.0),
        size: Point2D::new(122.0, 32.0),
    }
}

/// Build the open [`ThemePresetMenu`] and its anchored screen rect, or `None`
/// when the menu is closed.
pub fn open_menu_with_rect(
    state: &EditorState,
    panel_rect: Rect,
) -> Option<(ThemePresetMenu, Rect)> {
    if !state.editor_ui.variables_preset_menu_open {
        return None;
    }
    let menu = ThemePresetMenu::for_editor(state);
    let rect = menu.menu_rect(preset_anchor_rect(state, panel_rect));
    Some((menu, rect))
}

/// Update per-row hover state for an open preset dropdown.
/// Returns `(hover_changed, pointer_inside_menu)`.
pub fn update_hover(
    state: &mut EditorState,
    menu: &ThemePresetMenu,
    menu_rect: Rect,
    point: Point2D,
) -> (bool, bool) {
    let new_hover = menu
        .hit_test(menu_rect, point)
        .and_then(preset_hit_to_button);
    let changed = new_hover != state.editor_ui.variables_preset_menu_hover;
    if changed {
        state.editor_ui.variables_preset_menu_hover = new_hover;
    }
    (changed, menu_rect.contains(point))
}

/// Close the preset dropdown and discard any active preset-name draft.
pub fn close_menu(state: &mut EditorState) {
    let had_name_focus = state.editor_ui.preset_name_input_active();
    let ui = &mut state.editor_ui;
    ui.variables_preset_menu_open = false;
    ui.variables_preset_name_focus = false;
    if had_name_focus {
        state.ui.property_input_draft.clear();
        state.ui.property_caret_pos = 0;
        state.ui.property_draft_select_all = false;
    }
}

/// Outcome of probing a pointer press against the open theme-preset dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetMenuPressProbe {
    /// Menu is not open (or variables panel is hidden).
    NotOpen,
    /// Press landed outside the dropdown; `closed_menu` is `true` when it was
    /// not on the anchor trigger button and the menu was dismissed.
    Outside { closed_menu: bool },
    /// Press landed on a row inside the dropdown.
    Hit(PresetMenuHit),
}

/// Hit-test the open preset dropdown for `point`, closing the dropdown when a
/// press lands outside both the menu and its anchor button.
pub fn probe_menu_press(
    state: &mut EditorState,
    panel_rect: Option<Rect>,
    point: Point2D,
) -> PresetMenuPressProbe {
    let Some(panel_rect) = panel_rect else {
        return PresetMenuPressProbe::NotOpen;
    };
    let Some((menu, rect)) = open_menu_with_rect(state, panel_rect) else {
        return PresetMenuPressProbe::NotOpen;
    };
    match menu.hit_test(rect, point) {
        Some(hit) => PresetMenuPressProbe::Hit(hit),
        None => {
            let on_anchor = preset_anchor_rect(state, panel_rect).contains(point);
            if !on_anchor {
                close_menu(state);
            }
            PresetMenuPressProbe::Outside {
                closed_menu: !on_anchor,
            }
        }
    }
}

/// Activate the inline "Save Current as Preset..." name input.
pub fn begin_save_current(state: &mut EditorState, now_ms: u64) {
    state.editor_ui.variables_preset_name_focus = true;
    state.ui.property_input_draft.clear();
    state.ui.property_caret_pos = 0;
    state.ui.property_draft_select_all = false;
    state.ui.property_caret_anchor_ms = now_ms;
}

/// Load preset `idx` with a single undo history snapshot and close the menu.
pub fn apply_load_preset(state: &mut EditorState, idx: usize) {
    let snap = state.snapshot_for_history();
    if state.load_theme_preset(idx) {
        state.history_push_past(snap);
    }
    close_menu(state);
}

/// Delete app-level preset `idx` (non-document edit; menu stays open).
pub fn apply_delete_preset(state: &mut EditorState, idx: usize) {
    if let Some(id) = state.theme_presets.get(idx).map(|p| p.id.clone()) {
        let _ = state.delete_theme_preset(&id);
    }
}

/// Close the menu and queue an `.optheme` import or export dialog request.
pub fn queue_preset_io(state: &mut EditorState, io: ThemePresetIo) {
    close_menu(state);
    state.editor_ui.pending_theme_preset_io = Some(io);
}

/// Handle Enter while the preset-name input is active.
/// Returns `None` when inactive, `Some(false)` when blank (swallowed), or
/// `Some(true)` when saved (caller should repaint).
pub fn commit_name_if_active(state: &mut EditorState, now_ms: u64) -> Option<bool> {
    if !state.editor_ui.preset_name_input_active() {
        return None;
    }
    let name = state.ui.property_input_draft.clone();
    if name.trim().is_empty() {
        return Some(false);
    }
    let _ = state.save_theme_preset(&name, now_ms);
    state.editor_ui.variables_preset_name_focus = false;
    state.ui.property_input_draft.clear();
    state.ui.property_caret_pos = 0;
    Some(true)
}

/// Handle Escape while the preset-name input is active (closes input only,
/// keeping the preset dropdown open). Returns whether it was consumed.
pub fn escape_name_if_active(state: &mut EditorState) -> bool {
    if !state.editor_ui.preset_name_input_active() {
        return false;
    }
    state.editor_ui.variables_preset_name_focus = false;
    state.ui.property_input_draft.clear();
    state.ui.property_caret_pos = 0;
    true
}

fn panel_label_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { size * 0.55 } else { size })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_and_escape_manage_preset_name_draft() {
        let mut state = EditorState::starter();
        state.editor_ui.variables_preset_menu_open = true;
        begin_save_current(&mut state, 100);
        assert!(state.editor_ui.preset_name_input_active());
        assert_eq!(commit_name_if_active(&mut state, 110), Some(false));
        state.ui.property_input_draft = "Brand".into();
        assert_eq!(commit_name_if_active(&mut state, 120), Some(true));
        assert_eq!(state.theme_presets.len(), 1);
        assert!(state.editor_ui.variables_preset_menu_open);

        begin_save_current(&mut state, 130);
        state.ui.property_input_draft = "Temp".into();
        assert!(escape_name_if_active(&mut state));
        assert!(!state.editor_ui.variables_preset_name_focus);
        assert!(state.ui.property_input_draft.is_empty());
        assert!(state.editor_ui.variables_preset_menu_open);
    }
}
