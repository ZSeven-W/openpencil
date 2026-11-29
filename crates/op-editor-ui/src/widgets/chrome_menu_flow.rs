//! Shared TopBar chrome-overlay press dispatch (FileMenu, ExportQuickMenu,
//! and Figma/HTML Import modal).
//!
//! Single-sources the press hit-testing, `FileMenuChoice` -> `FileAction`
//! mapping, collaboration gate classification, and modal close transitions
//! previously duplicated across `op-host-native/src/widget_host/property_input_dispatch.rs`
//! and `op-host-web/src/widget_host/chrome_menu_press.rs`.

use op_editor_core::editor_ui_state::FileAction;
use op_editor_core::figma_import_state::ImportSource;
use op_editor_core::host_press_transitions as core_press;
use op_editor_core::{ButtonPressTarget, CollabGateAction, EditorState, FigmaImportSelection};

use crate::widgets::figma_import::{FigmaImportHit, FigmaImportModal};
use crate::widgets::file_menu::{FileMenu, FileMenuChoice, MenuHit};
use crate::widgets::press_flow::{self, ExportQuickMenuPress};
use crate::{Point2D, Rect};

/// Outcome of pressing inside or outside the Figma/HTML import modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FigmaImportPressOutcome {
    /// Close button clicked (modal already closed and cancel action queued if needed).
    Closed,
    /// Outside press dismissed modal (already closed; host blurs chrome inputs).
    ClosedOutside,
    /// Blank press on modal interior chrome (host blurs chrome inputs).
    BlurInside,
    /// User chose an import action (DropZone / Page / ImportAll). Native gates
    /// collaboration permissions before calling [`apply_figma_import_action`].
    QueueAction(FileAction),
}

/// Classify a press against the open Figma/HTML import modal, update pressed
/// state, and apply non-mutating close transitions immediately.
pub fn press_figma_import_modal(
    state: &mut EditorState,
    point: Point2D,
    viewport_w: f32,
    viewport_h: f32,
) -> FigmaImportPressOutcome {
    let modal = FigmaImportModal::for_editor(state);
    let panel_rect = modal.rect(viewport_w, viewport_h);
    let hit = modal.hit_test(panel_rect, point);
    state.editor_ui.pressed_button = crate::widgets::editor_state_ext::figma_import_button(hit)
        .map(ButtonPressTarget::FigmaImport);
    match hit {
        FigmaImportHit::Close => {
            if modal.page_selection_active() {
                state.editor_ui.pending_file_action =
                    Some(FileAction::FinishFigmaImport(FigmaImportSelection::Cancel));
            }
            state.editor_ui.figma_import_open = false;
            state.editor_ui.figma_import_hover = None;
            FigmaImportPressOutcome::Closed
        }
        FigmaImportHit::Outside => {
            if modal.page_selection_active() {
                state.editor_ui.pending_file_action =
                    Some(FileAction::FinishFigmaImport(FigmaImportSelection::Cancel));
            }
            state.editor_ui.figma_import_open = false;
            state.editor_ui.figma_import_hover = None;
            FigmaImportPressOutcome::ClosedOutside
        }
        FigmaImportHit::DropZone => {
            let action = match state.editor_ui.import_source {
                ImportSource::Figma => FileAction::ImportFigma,
                ImportSource::Html => FileAction::ImportHtml,
            };
            FigmaImportPressOutcome::QueueAction(action)
        }
        FigmaImportHit::Page(index) => FigmaImportPressOutcome::QueueAction(
            FileAction::FinishFigmaImport(FigmaImportSelection::Page(index)),
        ),
        FigmaImportHit::ImportAll => FigmaImportPressOutcome::QueueAction(
            FileAction::FinishFigmaImport(FigmaImportSelection::All),
        ),
        FigmaImportHit::Inside => FigmaImportPressOutcome::BlurInside,
    }
}

/// Commit a queued Figma/HTML import action and close the modal.
pub fn apply_figma_import_action(state: &mut EditorState, action: FileAction) {
    state.editor_ui.pending_file_action = Some(action);
    state.editor_ui.figma_import_open = false;
    state.editor_ui.figma_import_hover = None;
}

/// Outcome of pressing against the open File dropdown menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMenuPressOutcome {
    /// Press landed on interior chrome or an inert row; no state change.
    Swallow,
    /// Press landed outside the menu; menu has been closed (host blurs inputs & marks dirty).
    ClosedOutside,
    /// User clicked a menu row; host gates collab if applicable, then calls
    /// [`apply_file_menu_choice`].
    Selected(FileMenuChoice),
}

/// Collaboration gate action required before applying a [`FileMenuChoice`].
pub fn file_menu_collab_gate(choice: FileMenuChoice) -> CollabGateAction {
    match choice {
        FileMenuChoice::Home
        | FileMenuChoice::SaveAsTemplate
        | FileMenuChoice::ExportImage
        | FileMenuChoice::ExportAllFrames
        | FileMenuChoice::ExportSlideshowHtml
        | FileMenuChoice::ExportPptx
        | FileMenuChoice::Share
        | FileMenuChoice::ClearRecent
        | FileMenuChoice::NewFromTemplate => CollabGateAction::LocalUi,
        FileMenuChoice::NewFile | FileMenuChoice::OpenFile | FileMenuChoice::OpenRecent(_) => {
            CollabGateAction::ReplaceDocument
        }
        FileMenuChoice::Save => CollabGateAction::SaveShared,
        FileMenuChoice::SaveAs => CollabGateAction::SaveFork,
    }
}

/// Hit-test a press against the open File menu dropdown.
pub fn press_file_menu(
    state: &mut EditorState,
    anchor: Rect,
    point: Point2D,
    now_secs: u64,
) -> FileMenuPressOutcome {
    let menu = FileMenu::from_editor_ui(&state.editor_ui, now_secs);
    let menu_rect = menu.rect_at(anchor);
    match menu.hit(menu_rect, point) {
        MenuHit::Row(row) => match menu.choice_for_row(row) {
            Some(choice) => FileMenuPressOutcome::Selected(choice),
            None => FileMenuPressOutcome::Swallow,
        },
        MenuHit::Inside => FileMenuPressOutcome::Swallow,
        MenuHit::Outside => {
            state.editor_ui.file_menu_open = false;
            state.editor_ui.file_menu.hover = None;
            FileMenuPressOutcome::ClosedOutside
        }
    }
}

/// Apply a selected [`FileMenuChoice`] and close the File dropdown.
///
/// `allow_save_as_template` enables the native scene-template save prompt;
/// web passes `false` to close the menu without requesting a local template save.
pub fn apply_file_menu_choice(
    state: &mut EditorState,
    choice: FileMenuChoice,
    now_ms: u64,
    allow_save_as_template: bool,
) {
    state.editor_ui.file_menu_open = false;
    state.editor_ui.file_menu.hover = None;
    match choice {
        FileMenuChoice::NewFromTemplate => {
            state.editor_ui.open_scene_template_center(now_ms);
        }
        FileMenuChoice::SaveAsTemplate => {
            if allow_save_as_template {
                state.editor_ui.scene_template_center.request_save_current();
            }
        }
        other => {
            state.editor_ui.pending_file_action = Some(match other {
                FileMenuChoice::Home => FileAction::Home,
                FileMenuChoice::NewFile => FileAction::New,
                FileMenuChoice::OpenFile => FileAction::Open,
                FileMenuChoice::Save => FileAction::Save,
                FileMenuChoice::SaveAs => FileAction::SaveAs,
                FileMenuChoice::ExportImage => FileAction::ExportImage,
                FileMenuChoice::ExportAllFrames => FileAction::ExportAllFrames,
                FileMenuChoice::ExportSlideshowHtml => FileAction::ExportSlideshowHtml,
                FileMenuChoice::ExportPptx => FileAction::ExportPptx,
                FileMenuChoice::Share => FileAction::Share,
                FileMenuChoice::OpenRecent(i) => FileAction::OpenRecent(i),
                FileMenuChoice::ClearRecent => FileAction::ClearRecent,
                FileMenuChoice::NewFromTemplate | FileMenuChoice::SaveAsTemplate => unreachable!(),
            });
        }
    }
}

/// Outcome of pressing against the open Export quick-menu dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportQuickMenuOutcome {
    /// Press landed on interior chrome; swallow without repainting.
    Swallow,
    /// Action applied and menu closed; host marks dirty.
    Applied,
    /// Outside press closed the menu; host blurs focused inputs and marks dirty.
    ClosedOutside,
}

/// Hit-test and apply a press against the Export quick-menu dropdown, closing
/// the menu automatically on an outside press.
pub fn press_export_quick_menu(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> ExportQuickMenuOutcome {
    match press_flow::press_export_quick_menu(state, panel_rect, point) {
        ExportQuickMenuPress::Swallow => ExportQuickMenuOutcome::Swallow,
        ExportQuickMenuPress::Applied => ExportQuickMenuOutcome::Applied,
        ExportQuickMenuPress::Outside => {
            core_press::close_export_quick_menu(&mut state.editor_ui);
            ExportQuickMenuOutcome::ClosedOutside
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_menu_choice_sets_pending_action_and_closes_menu() {
        let mut state = EditorState::starter();
        state.editor_ui.file_menu_open = true;
        apply_file_menu_choice(&mut state, FileMenuChoice::ExportImage, 10, true);
        assert!(!state.editor_ui.file_menu_open);
        assert_eq!(
            state.editor_ui.pending_file_action,
            Some(FileAction::ExportImage)
        );
    }

    #[test]
    fn figma_import_outside_press_closes_modal() {
        let mut state = EditorState::starter();
        state.editor_ui.figma_import_open = true;
        assert_eq!(
            press_figma_import_modal(&mut state, Point2D::new(2.0, 2.0), 1280.0, 800.0),
            FigmaImportPressOutcome::ClosedOutside
        );
        assert!(!state.editor_ui.figma_import_open);
    }
}
