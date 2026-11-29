//! Shared dropdown and overlay hover-update helpers.
//!
//! Single-sources pointer-hover tracking for open dropdowns (FileMenu,
//! ExportQuickMenu, ImportMenu, ShapePicker, Export scale/format pickers) so
//! `op-host-native`, `op-host-web`, and Wave 5b's `jian-kit` overlays do not
//! duplicate identical hover-diff blocks.

use op_editor_core::EditorState;

use crate::widgets::file_menu::FileMenu;
use crate::widgets::shape_picker::{SelectHit as ShapeSelectHit, ShapePicker};
use crate::widgets::{ExportQuickMenu, ImportMenu, PropertyPanel};
use crate::{Point2D, Rect};

/// Update `file_menu.hover` when the File menu is open. Returns `true` if hover changed.
pub fn update_file_menu_hover(
    state: &mut EditorState,
    anchor: Rect,
    point: Point2D,
    now_secs: u64,
) -> bool {
    if !state.editor_ui.file_menu_open {
        return false;
    }
    let menu = FileMenu::from_editor_ui(&state.editor_ui, now_secs);
    let panel = menu.rect_at(anchor);
    let new_hover = menu.hovered_at(panel, point);
    if new_hover != state.editor_ui.file_menu.hover {
        state.editor_ui.file_menu.hover = new_hover;
        return true;
    }
    false
}

/// Update `export_quick_menu_hover` when the Export quick menu is open.
pub fn update_export_quick_menu_hover(
    state: &mut EditorState,
    menu_rect: Rect,
    point: Point2D,
) -> bool {
    if !state.editor_ui.export_quick_menu_open {
        return false;
    }
    let menu = ExportQuickMenu::for_editor_ui(&state.editor_ui);
    let new_hover = menu.hovered_at(menu_rect, point);
    if new_hover != state.editor_ui.export_quick_menu_hover {
        state.editor_ui.export_quick_menu_hover = new_hover;
        return true;
    }
    false
}

/// Update `import_menu.hover` when the Import dropdown is open.
pub fn update_import_menu_hover(
    state: &mut EditorState,
    anchor: Rect,
    viewport: Rect,
    point: Point2D,
) -> bool {
    if !state.editor_ui.import_menu_open {
        return false;
    }
    let menu = ImportMenu::for_editor_ui(&state.editor_ui);
    let new_hover = match menu.hit(anchor, viewport, point) {
        crate::widgets::import_menu::SelectHit::Row(idx) => Some(idx),
        crate::widgets::import_menu::SelectHit::Inside
        | crate::widgets::import_menu::SelectHit::Outside => None,
    };
    if new_hover != state.editor_ui.import_menu.hover {
        state.editor_ui.import_menu.hover = new_hover;
        return true;
    }
    false
}

/// Update `shape_picker.hover` when the Shape picker popup is open.
pub fn update_shape_picker_hover(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> bool {
    if !state.editor_ui.shape_picker.open {
        return false;
    }
    let picker = ShapePicker::for_editor_ui(&state.editor_ui);
    let new_hover = match picker.hit_popup(panel_rect, point) {
        ShapeSelectHit::Row(idx) => Some(idx),
        ShapeSelectHit::Inside | ShapeSelectHit::Outside => None,
    };
    if new_hover != state.editor_ui.shape_picker.hover {
        state.editor_ui.shape_picker.hover = new_hover;
        return true;
    }
    false
}

/// Update `export_picker_hover` when a PropertyPanel Export scale/format popup is open.
pub fn update_export_picker_hover(
    state: &mut EditorState,
    panel: &PropertyPanel,
    property_rect: Rect,
    point: Point2D,
) -> bool {
    if !state.editor_ui.export_scale_picker_open && !state.editor_ui.export_format_picker_open {
        return false;
    }
    let new_hover = panel.export_picker_row_at(property_rect, point);
    if new_hover != state.editor_ui.export_picker_hover {
        state.editor_ui.export_picker_hover = new_hover;
        return true;
    }
    false
}

/// Update `fill_type_picker.hover` when the Fill-type select popup is open.
pub fn update_fill_type_picker_hover(
    state: &mut EditorState,
    panel: &PropertyPanel,
    property_rect: Rect,
    point: Point2D,
) -> bool {
    if !state.editor_ui.fill_type_picker.open {
        return false;
    }
    let new_hover = panel.fill_type_picker_row_at(property_rect, point);
    if new_hover != state.editor_ui.fill_type_picker.hover {
        state.editor_ui.fill_type_picker.hover = new_hover;
        return true;
    }
    false
}

/// Update `compositing_picker.hover` when the Compositing select popup is open.
pub fn update_compositing_picker_hover(
    state: &mut EditorState,
    panel: &PropertyPanel,
    property_rect: Rect,
    point: Point2D,
) -> bool {
    if !state.editor_ui.compositing_picker.open {
        return false;
    }
    let new_hover = panel.compositing_picker_row_at(property_rect, point);
    if new_hover != state.editor_ui.compositing_picker.hover {
        state.editor_ui.compositing_picker.hover = new_hover;
        return true;
    }
    false
}

/// Update `effect_add_menu_hover` when the Effects "+" add menu is open.
pub fn update_effect_add_menu_hover(
    state: &mut EditorState,
    panel: &PropertyPanel,
    property_rect: Rect,
    point: Point2D,
) -> bool {
    if !state.editor_ui.effect_add_picker_open {
        return false;
    }
    let new_hover = panel.effect_add_menu_row_at(property_rect, point);
    if new_hover != state.editor_ui.effect_add_menu_hover {
        state.editor_ui.effect_add_menu_hover = new_hover;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_menus_do_not_report_hover_changes() {
        let mut state = EditorState::starter();
        let pt = Point2D::new(20.0, 20.0);
        let rect = Rect::xywh(0.0, 0.0, 200.0, 200.0);
        assert!(!update_file_menu_hover(&mut state, rect, pt, 0));
        assert!(!update_export_quick_menu_hover(&mut state, rect, pt));
        assert!(!update_import_menu_hover(&mut state, rect, rect, pt));
        assert!(!update_shape_picker_hover(&mut state, rect, pt));
    }
}
