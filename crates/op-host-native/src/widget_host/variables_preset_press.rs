//! Theme-preset dropdown dispatch — the native seam for #20.
//!
//! The dropdown itself is the shared `ThemePresetMenu` widget
//! (op-editor-ui `widgets/variables_preset_menu.rs`). This module
//! anchors it under the variables panel's preset button and routes
//! presses into the `EditorState` preset store + the pending
//! `.optheme` IO drained by op-host-desktop `theme_preset_host.rs`.
//!
//! TS flows mirrored: `variable-theme-manager.tsx:131-164` (save /
//! load / delete / import / export) + the outside-mousedown close at
//! `:53-76`.

use super::WidgetHostNative;
use op_editor_core::editor_ui_state::ThemePresetIo;
use op_editor_ui::widgets::variables_preset_flow as preset_flow;
use op_editor_ui::widgets::{PresetMenuHit, ThemePresetMenu};
use op_editor_ui::{Point2D, Rect};

impl WidgetHostNative {
    #[cfg(test)]
    fn variables_preset_anchor(&self, panel_rect: Rect) -> Rect {
        preset_flow::preset_anchor_rect(&self.editor_state, panel_rect)
    }

    /// The open preset dropdown + its rect, or `None` while closed / no panel.
    pub(in crate::widget_host) fn variables_preset_menu_with_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<(ThemePresetMenu, Rect)> {
        let panel_rect = self.variables_panel_rect(viewport_w, viewport_h)?;
        preset_flow::open_menu_with_rect(&self.editor_state, panel_rect)
    }

    /// Update the per-row hover for the open preset dropdown on a cursor move.
    pub(in crate::widget_host) fn update_variables_preset_menu_hover(
        &mut self,
        x: f32,
        viewport_w: f32,
        viewport_h: f32,
        y: f32,
    ) -> bool {
        let Some((menu, menu_rect)) = self.variables_preset_menu_with_rect(viewport_w, viewport_h)
        else {
            return false;
        };
        let (changed, inside) =
            preset_flow::update_hover(&mut self.editor_state, &menu, menu_rect, Point2D::new(x, y));
        if changed {
            self.mark_dirty();
        }
        inside
    }

    /// Press routing for the open preset dropdown.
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
                if !self.collab_allows_variables_mutation() {
                    preset_flow::close_menu(&mut self.editor_state);
                    return true;
                }
                self.commit_property_focus_if_any();
                preset_flow::apply_load_preset(&mut self.editor_state, idx);
            }
            PresetMenuHit::Delete(idx) => {
                preset_flow::apply_delete_preset(&mut self.editor_state, idx);
            }
            PresetMenuHit::Import => {
                if !self.collab_allows_variables_mutation() {
                    preset_flow::close_menu(&mut self.editor_state);
                    return true;
                }
                preset_flow::queue_preset_io(&mut self.editor_state, ThemePresetIo::Import);
            }
            PresetMenuHit::Export => {
                preset_flow::queue_preset_io(&mut self.editor_state, ThemePresetIo::Export);
            }
        }
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn commit_variables_preset_name_if_any(&mut self) -> bool {
        let Some(saved) = preset_flow::commit_name_if_active(&mut self.editor_state, self.now_ms)
        else {
            return false;
        };
        if saved {
            self.mark_dirty();
        }
        true
    }

    pub(in crate::widget_host) fn escape_variables_preset_name(&mut self) -> bool {
        if preset_flow::escape_name_if_active(&mut self.editor_state) {
            self.mark_dirty();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jian_ops_schema::variable::{VariableKind, VariableScalar};
    use op_editor_core::editor_ui_state::ThemePresetIo;

    const VIEWPORT_W: f32 = 1280.0;
    const VIEWPORT_H: f32 = 900.0;

    fn host_with_open_preset_menu(preset_count: usize) -> WidgetHostNative {
        let mut host = WidgetHostNative::new();
        assert!(host.editor_state_mut().create_variable(
            "brand",
            VariableKind::Color,
            VariableScalar::Str("#ff0000".into()),
        ));
        for i in 0..preset_count {
            assert!(host
                .editor_state_mut()
                .save_theme_preset(&format!("kit-{i}"), 100 + i as u64));
        }
        host.editor_state_mut().theme_presets_dirty = false;
        host.editor_state_mut().editor_ui.variables_panel_open = true;
        host.editor_state_mut().editor_ui.variables_preset_menu_open = true;
        host
    }

    fn center(r: Rect) -> (f32, f32) {
        (r.origin.x + r.size.x / 2.0, r.origin.y + r.size.y / 2.0)
    }

    #[test]
    fn preset_menu_rect_sits_under_the_panel_header_and_covers_the_stub() {
        let host = host_with_open_preset_menu(0);
        let panel = host
            .variables_panel_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("panel open");
        let (_, rect) = host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("menu open");
        // Anchored below the 44px header + 6px button y + 32 button
        // h + 4 gap.
        assert_eq!(rect.origin.y, panel.origin.y + 6.0 + 32.0 + 4.0);
        assert!(rect.origin.x > panel.origin.x);
        assert_eq!(rect.size.x, 224.0);
        // Tall enough to fully cover the panel's 144px stub menu.
        assert!(rect.size.y > 144.0);
    }

    #[test]
    fn save_row_activates_the_name_input_and_enter_saves() {
        let mut host = host_with_open_preset_menu(0);
        let (menu, rect) = host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("menu open");
        // Save row = first row inside the popover.
        let save_point = (rect.origin.x + 20.0, rect.origin.y + 4.0 + 18.0);
        assert_eq!(
            menu.hit_test(rect, Point2D::new(save_point.0, save_point.1)),
            Some(op_editor_ui::widgets::PresetMenuHit::SaveCurrent)
        );
        assert!(host.apply_press(save_point.0, save_point.1, VIEWPORT_W, VIEWPORT_H));
        assert!(host.editor_state().editor_ui.variables_preset_name_focus);

        for c in "Brand kit".chars() {
            assert!(host.apply_text(c));
        }
        assert_eq!(host.editor_state().ui.property_input_draft, "Brand kit");
        assert!(host.apply_send());
        let state = host.editor_state();
        assert_eq!(state.theme_presets.len(), 1);
        assert_eq!(state.theme_presets[0].name, "Brand kit");
        assert!(state.theme_presets_dirty, "persist pump must fire");
        assert!(!state.editor_ui.variables_preset_name_focus);
        assert!(
            state.editor_ui.variables_preset_menu_open,
            "menu stays open after a save (TS keeps the popover)"
        );
    }

    #[test]
    fn blank_name_enter_keeps_the_input_and_escape_discards_it() {
        let mut host = host_with_open_preset_menu(0);
        host.editor_state_mut()
            .editor_ui
            .variables_preset_name_focus = true;
        assert!(host.apply_send());
        assert!(host.editor_state().editor_ui.variables_preset_name_focus);
        assert!(host.editor_state().theme_presets.is_empty());

        assert!(host.apply_text('x'));
        assert!(host.apply_escape());
        let state = host.editor_state();
        assert!(!state.editor_ui.variables_preset_name_focus);
        assert!(state.editor_ui.variables_preset_menu_open);
        assert!(state.ui.property_input_draft.is_empty());
        assert!(state.theme_presets.is_empty());
    }

    #[test]
    fn load_row_merges_the_preset_and_pushes_one_undo_step() {
        let mut host = host_with_open_preset_menu(1);
        // Re-color the live variable so the preset differs.
        assert!(host
            .editor_state_mut()
            .set_variable_color("brand", "#0000ff"));
        let depth_before = host.editor_state().history.past.len();
        let (menu, rect) = host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("menu open");
        let row = rect.origin.y + 4.0 + 36.0 + 9.0 + 15.0; // first list row center
        assert_eq!(
            menu.hit_test(rect, Point2D::new(rect.origin.x + 20.0, row)),
            Some(op_editor_ui::widgets::PresetMenuHit::Load(0))
        );
        assert!(host.apply_press(rect.origin.x + 20.0, row, VIEWPORT_W, VIEWPORT_H));
        let state = host.editor_state();
        assert_eq!(
            state.resolve_variable("brand"),
            Some(&VariableScalar::Str("#ff0000".into())),
            "preset value overwrote the live one"
        );
        assert_eq!(state.history.past.len(), depth_before + 1);
        assert!(!state.editor_ui.variables_preset_menu_open, "load closes");
    }

    #[test]
    fn delete_row_removes_the_preset_without_history() {
        let mut host = host_with_open_preset_menu(2);
        let depth_before = host.editor_state().history.past.len();
        let (menu, rect) = host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("menu open");
        let row_y = rect.origin.y + 4.0 + 36.0 + 9.0 + 15.0;
        let trash_x = rect.origin.x + rect.size.x - 12.0 - 9.0;
        assert_eq!(
            menu.hit_test(rect, Point2D::new(trash_x, row_y)),
            Some(op_editor_ui::widgets::PresetMenuHit::Delete(0))
        );
        assert!(host.apply_press(trash_x, row_y, VIEWPORT_W, VIEWPORT_H));
        let state = host.editor_state();
        assert_eq!(state.theme_presets.len(), 1);
        assert_eq!(state.theme_presets[0].name, "kit-1");
        assert!(state.theme_presets_dirty);
        assert_eq!(state.history.past.len(), depth_before);
        assert!(state.editor_ui.variables_preset_menu_open, "menu stays");
    }

    #[test]
    fn import_and_export_rows_raise_pending_io_and_close_the_menu() {
        for (pick_export, expected) in [
            (false, ThemePresetIo::Import),
            (true, ThemePresetIo::Export),
        ] {
            let mut host = host_with_open_preset_menu(0);
            let (menu, rect) = host
                .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
                .expect("menu open");
            // Rows from the bottom: export, then import above it.
            let y =
                rect.origin.y + rect.size.y - 4.0 - if pick_export { 18.0 } else { 36.0 + 18.0 };
            let hit = menu.hit_test(rect, Point2D::new(rect.origin.x + 20.0, y));
            assert_eq!(
                hit,
                Some(if pick_export {
                    op_editor_ui::widgets::PresetMenuHit::Export
                } else {
                    op_editor_ui::widgets::PresetMenuHit::Import
                })
            );
            assert!(host.apply_press(rect.origin.x + 20.0, y, VIEWPORT_W, VIEWPORT_H));
            let state = host.editor_state();
            assert_eq!(state.editor_ui.pending_theme_preset_io, Some(expected));
            assert!(!state.editor_ui.variables_preset_menu_open);
        }
    }

    #[test]
    fn outside_press_closes_the_menu_and_falls_through() {
        let mut host = host_with_open_preset_menu(0);
        let (_, rect) = host
            .variables_preset_menu_with_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("menu open");
        // A point on the bare canvas well below the menu.
        let _ = host.apply_press(
            rect.origin.x + 10.0,
            rect.origin.y + rect.size.y + 500.0,
            VIEWPORT_W,
            VIEWPORT_H,
        );
        assert!(
            !host.editor_state().editor_ui.variables_preset_menu_open,
            "outside mousedown closes the popover (TS document handler)"
        );
    }

    #[test]
    fn anchor_press_does_not_double_toggle() {
        let mut host = host_with_open_preset_menu(0);
        let panel = host
            .variables_panel_rect(VIEWPORT_W, VIEWPORT_H)
            .expect("panel open");
        let anchor = host.variables_preset_anchor(panel);
        let (ax, ay) = center(anchor);
        // The press lands on the panel's own preset-button toggle —
        // it must CLOSE the menu (not close-then-reopen).
        let _ = host.apply_press(ax, ay, VIEWPORT_W, VIEWPORT_H);
        assert!(
            !host.editor_state().editor_ui.variables_preset_menu_open,
            "clicking the preset button while open closes the menu"
        );
    }
}
