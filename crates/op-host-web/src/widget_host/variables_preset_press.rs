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
use op_editor_ui::widgets::host_dispatch_bridge::VariablesHostExt;
#[cfg(test)]
use op_editor_ui::widgets::PresetMenuHit;
use op_editor_ui::widgets::ThemePresetMenu;
#[cfg(test)]
use op_editor_ui::Point2D;
use op_editor_ui::Rect;

impl WidgetHost {
    pub(in crate::widget_host) fn dispatch_variables_preset_press(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        VariablesHostExt::dispatch_variables_preset_press(self, x, y, vw, vh)
    }

    pub(in crate::widget_host) fn variables_preset_menu_with_rect(
        &self,
        vw: f32,
        vh: f32,
    ) -> Option<(ThemePresetMenu, Rect)> {
        VariablesHostExt::variables_preset_menu_with_rect(self, vw, vh)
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
