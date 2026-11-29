//! Shared top-tier overlay press flows (CollabPanel & ImportMenu).
//!
//! Single-sources modal overlay press handling so `op-host-native`,
//! `op-host-web`, and Wave 5b's `jian-kit` Portal stack share identical hit and
//! outside-dismiss transitions.

use op_editor_core::EditorState;

use crate::widgets::{CollabPanel, CollabPanelHit, ImportMenu, ImportMenuChoice};
use crate::{Point2D, Rect};

/// Outcome of pressing while the Collaboration panel is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollabPanelPressOutcome {
    /// Hit handled inside the panel; caller marks dirty and consumes press.
    InsideHandled,
    /// User clicked a copy-invite / copy-endpoint button; host copies text.
    CopyText(String),
    /// Outside press closed the panel; caller blurs focused inputs and marks dirty.
    ClosedOutside,
}

/// Dispatch a press against the Collaboration popover when it is open (and not
/// shadowed by the login modal). Returns `None` when the panel is inactive.
pub fn press_collab_panel(
    state: &mut EditorState,
    point: Point2D,
    viewport_width: f32,
    viewport_height: f32,
    traffic_controls: bool,
) -> Option<CollabPanelPressOutcome> {
    if !state.editor_ui.collab.panel.open
        || ((state.editor_ui.account_ui_available || state.editor_ui.touch_chrome())
            && state.editor_ui.login_modal_open)
    {
        return None;
    }
    let panel = CollabPanel::for_editor_ui(&state.editor_ui)?;
    let panel_rect = if traffic_controls {
        crate::widgets::touch_overlay_geometry::collaboration_panel_rect(
            state,
            &panel,
            viewport_width,
            viewport_height,
        )
    } else {
        let top_bar_rect = Rect::xywh(0.0, 0.0, viewport_width, crate::widgets::TOP_BAR_HEIGHT);
        let top_bar =
            crate::widgets::TopBar::for_editor_ui(&state.editor_ui).with_traffic_controls(false);
        panel.rect_at(
            top_bar.collaboration_chip_rect_estimated(top_bar_rect),
            Rect::xywh(0.0, 0.0, viewport_width, viewport_height),
        )
    };
    if let Some(hit) = panel.hit_test(panel_rect, point) {
        match hit {
            CollabPanelHit::CopyInvite(invite) | CollabPanelHit::CopyShareEndpoint(invite) => {
                Some(CollabPanelPressOutcome::CopyText(invite))
            }
            hit => {
                let _ = crate::widgets::collab_ui::apply_panel_hit(&mut state.editor_ui, hit);
                Some(CollabPanelPressOutcome::InsideHandled)
            }
        }
    } else {
        state.editor_ui.collab.panel.open = false;
        state.editor_ui.collab.panel.join_address_focused = false;
        state.editor_ui.collab.panel.hover = None;
        Some(CollabPanelPressOutcome::ClosedOutside)
    }
}

/// Outcome of pressing while the Import dropdown is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMenuPressOutcome {
    /// Press landed on non-row interior chrome; swallow without closing.
    Swallow,
    /// User chose Figma import (menu already closed).
    OpenFigma,
    /// User chose HTML import (menu already closed).
    OpenHtml,
    /// Outside press closed the menu; caller blurs focused inputs.
    ClosedOutside,
}

/// Dispatch a press against the open Import dropdown.
pub fn press_import_menu(
    state: &mut EditorState,
    anchor: Rect,
    viewport: Rect,
    point: Point2D,
) -> ImportMenuPressOutcome {
    let menu = ImportMenu::for_editor_ui(&state.editor_ui);
    if matches!(
        menu.hit(anchor, viewport, point),
        crate::widgets::import_menu::SelectHit::Inside
    ) {
        return ImportMenuPressOutcome::Swallow;
    }
    let choice = menu.choice_at(anchor, viewport, point);
    crate::widgets::host_overlay_geometry::close_import_menu(state);
    match choice {
        Some(ImportMenuChoice::Figma) => ImportMenuPressOutcome::OpenFigma,
        Some(ImportMenuChoice::Html) => ImportMenuPressOutcome::OpenHtml,
        None => ImportMenuPressOutcome::ClosedOutside,
    }
}

/// Result of testing the top-most non-modal notice overlays (toast banner and
/// missing-fonts notice) in paint-reverse Z-order.
pub fn press_topmost_notices(
    state: &mut EditorState,
    toast_rect: Option<Rect>,
    point: Point2D,
    viewport_width: f32,
    viewport_height: f32,
    now_ms: u64,
) -> bool {
    crate::widgets::editor_toast_flow::press(state, toast_rect, point, now_ms)
        || crate::widgets::missing_fonts_notice::press(
            state,
            point,
            viewport_width,
            viewport_height,
        )
}

/// Result of pressing against the open locale picker overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocaleOverlayOutcome {
    /// Picker was not open.
    Inactive,
    /// Press landed on interior non-row chrome (swallow, no repaint).
    Swallow,
    /// A locale was selected (caller marks dirty).
    Selected,
    /// Outside press closed the picker (caller blurs inputs and marks dirty).
    ClosedOutside,
}

/// Dispatch a press against the locale picker overlay if open.
pub fn press_locale_picker_overlay(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> LocaleOverlayOutcome {
    use crate::widgets::press_flow::{self, LocalePickerPress};
    if !state.editor_ui.locale_picker.open {
        return LocaleOverlayOutcome::Inactive;
    }
    match press_flow::press_locale_picker(state, panel_rect, point) {
        LocalePickerPress::Swallow => LocaleOverlayOutcome::Swallow,
        LocalePickerPress::Selected => LocaleOverlayOutcome::Selected,
        LocalePickerPress::Outside => {
            op_editor_core::host_press_transitions::close_locale_picker(&mut state.editor_ui);
            LocaleOverlayOutcome::ClosedOutside
        }
    }
}

/// Dispatch a press against the open Export dialog. Returns `Some(needs_blur)`
/// when the dialog was open and claimed the press, or `None` when closed.
pub fn press_export_dialog_overlay(
    state: &mut EditorState,
    point: Point2D,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<bool> {
    if !state.editor_ui.export_dialog_open {
        return None;
    }
    let inside = crate::widgets::ExportDialog::press_for_editor(
        state,
        point,
        viewport_width,
        viewport_height,
    );
    Some(!inside)
}

/// Return the missing-fonts modal rect if open.
pub fn missing_fonts_modal_rect(
    state: &EditorState,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<Rect> {
    crate::widgets::MissingFontsPanel::for_editor(state)
        .map(|panel| panel.rect(viewport_width, viewport_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_collab_panel_returns_none() {
        let mut state = EditorState::starter();
        assert_eq!(
            press_collab_panel(&mut state, Point2D::new(50.0, 50.0), 1280.0, 800.0, true),
            None
        );
    }

    #[test]
    fn outside_press_closes_import_menu() {
        let mut state = EditorState::starter();
        state.editor_ui.import_menu_open = true;
        let anchor = Rect::xywh(10.0, 10.0, 80.0, 32.0);
        let viewport = Rect::xywh(0.0, 0.0, 1280.0, 800.0);
        assert_eq!(
            press_import_menu(&mut state, anchor, viewport, Point2D::new(900.0, 700.0)),
            ImportMenuPressOutcome::ClosedOutside
        );
        assert!(!state.editor_ui.import_menu_open);
    }
}
