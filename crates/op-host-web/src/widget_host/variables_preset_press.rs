//! Theme-preset dropdown dispatch on the web host — the #20 seam, ported from
//! the native `widget_host/variables_preset_press.rs`.
//!
//! The dropdown itself is the shared `ThemePresetMenu` widget (op-editor-ui
//! `widgets/variables_preset_menu.rs`). This module anchors it under the
//! variables panel's preset button and routes presses into the `EditorState`
//! preset store + the pending `.optheme` IO drained host-side.
//!
//! TS flows mirrored: `variable-theme-manager.tsx:131-164` (save / load /
//! delete / import / export) + the outside-mousedown close at `:53-76`.

use super::WidgetHost;
use op_editor_core::editor_ui_state::ThemePresetIo;
use op_editor_ui::widgets::variables_preset_flow as preset_flow;
use op_editor_ui::widgets::{PresetMenuHit, ThemePresetMenu};
use op_editor_ui::{Point2D, Rect};

impl WidgetHost {
    /// The open preset dropdown + its rect, or `None` while closed / when the
    /// variables panel itself is hidden. Used by BOTH paint and press so they
    /// can't drift.
    pub(in crate::widget_host) fn variables_preset_menu_with_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<(ThemePresetMenu, Rect)> {
        let panel_rect = self.variables_panel_rect(viewport_w, viewport_h)?;
        preset_flow::open_menu_with_rect(&self.editor_state, panel_rect)
    }

    /// Press routing for the open preset dropdown. Runs BEFORE
    /// `dispatch_variables_panel_press` so the functional rows win over the
    /// panel's stub `TogglePresetMenu` mapping. Returns `false` when the press
    /// should continue to lower layers (an outside press closes the menu first,
    /// EXCEPT on the anchor button whose panel-side toggle owns the close).
    pub(in crate::widget_host) fn dispatch_variables_preset_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let panel_rect = self.variables_panel_rect(viewport_w, viewport_h);
        let hit = match preset_flow::probe_menu_press(
            &mut self.editor_state,
            panel_rect,
            Point2D::new(x, y),
        ) {
            preset_flow::PresetMenuPressProbe::NotOpen => return false,
            preset_flow::PresetMenuPressProbe::Outside { closed_menu } => {
                if closed_menu {
                    self.mark_dirty();
                }
                return false;
            }
            preset_flow::PresetMenuPressProbe::Hit(hit) => hit,
        };
        match hit {
            PresetMenuHit::SaveCurrent => {
                self.commit_property_focus_if_any();
                self.commit_variables_panel_header_focus_if_any();
                self.commit_variable_row_focus_if_any();
                preset_flow::begin_save_current(&mut self.editor_state, self.now_ms);
            }
            PresetMenuHit::NameInput | PresetMenuHit::Blank => {}
            PresetMenuHit::Load(idx) => {
                self.commit_property_focus_if_any();
                preset_flow::apply_load_preset(&mut self.editor_state, idx);
            }
            PresetMenuHit::Delete(idx) => {
                preset_flow::apply_delete_preset(&mut self.editor_state, idx);
            }
            PresetMenuHit::Import => {
                preset_flow::queue_preset_io(&mut self.editor_state, ThemePresetIo::Import);
            }
            PresetMenuHit::Export => {
                preset_flow::queue_preset_io(&mut self.editor_state, ThemePresetIo::Export);
            }
        }
        self.mark_dirty();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jian_ops_schema::variable::{VariableKind, VariableScalar};

    const VIEWPORT_W: f32 = 1280.0;
    const VIEWPORT_H: f32 = 900.0;

    fn host_with_open_preset_menu() -> WidgetHost {
        let mut host = WidgetHost::new();
        assert!(host.editor_state.create_variable(
            "brand",
            VariableKind::Color,
            VariableScalar::Str("#ff0000".into()),
        ));
        host.editor_state.editor_ui.variables_panel_open = true;
        host.editor_state.editor_ui.variables_preset_menu_open = true;
        host
    }

    #[test]
    fn menu_rect_is_some_only_while_the_panel_and_menu_are_open() {
        let mut host = host_with_open_preset_menu();
        assert!(host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .is_some());
        host.editor_state.editor_ui.variables_preset_menu_open = false;
        assert!(host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .is_none());
    }

    #[test]
    fn save_row_press_activates_name_input_and_enter_saves() {
        let mut host = host_with_open_preset_menu();
        let (menu, rect) = host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("menu open");
        // Save row = first row inside the popover (mirrors native test).
        let sx = rect.origin.x + 20.0;
        let sy = rect.origin.y + 4.0 + 18.0;
        assert_eq!(
            menu.hit_test(rect, Point2D::new(sx, sy)),
            Some(PresetMenuHit::SaveCurrent)
        );
        assert!(host.apply_press(sx, sy, VIEWPORT_W, VIEWPORT_H));
        assert!(host.editor_state.editor_ui.variables_preset_name_focus);

        for c in "Brand kit".chars() {
            assert!(host.apply_text(c));
        }
        assert_eq!(host.editor_state.ui.property_input_draft, "Brand kit");
        assert!(host.apply_send());
        assert_eq!(host.editor_state.theme_presets.len(), 1);
        assert_eq!(host.editor_state.theme_presets[0].name, "Brand kit");
        assert!(!host.editor_state.editor_ui.variables_preset_name_focus);
        // The popover stays open after a save (TS parity).
        assert!(host.editor_state.editor_ui.variables_preset_menu_open);
    }

    #[test]
    fn outside_press_closes_the_menu() {
        let mut host = host_with_open_preset_menu();
        // A press far outside the popover (top-left canvas corner) closes it
        // and falls through (returns false).
        assert!(!host.dispatch_variables_preset_press(2.0, 2.0, VIEWPORT_W, VIEWPORT_H));
        assert!(!host.editor_state.editor_ui.variables_preset_menu_open);
    }
}
