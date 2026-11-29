//! Shared image-panel popover press, toggle, keyboard, and selection-drag flow
//! for native and web hosts.
//!
//! Sits alongside `op_editor_core::host_image_panel_transitions` and
//! `image_popover_input_flow`, consolidating the widget-layer hit-testing and
//! popover-press routing that both hosts previously duplicated.

use op_editor_core::host_image_panel_transitions as image_ops;
use op_editor_core::EditorState;

use crate::widgets::image_popover_input_flow::{self as input_flow, ImageInputSelectionDrag};
use crate::widgets::property_panel_image_assets::{
    ImagePopoverInputGeometry, ImagePopoverInputKind,
};
use crate::widgets::{PropertyPanel, PropertyPanelAction};
use crate::{Point2D, Rect};

/// Outcome of routing a pointer press while Search or Generate image popover
/// is open.
pub enum ImagePopoverPressOutcome {
    /// A popover button / result hit that dispatches through
    /// `apply_property_action`.
    PropertyAction(PropertyPanelAction),
    /// A press inside the popover's text input starting a selection drag.
    BeginInputDrag {
        kind: ImagePopoverInputKind,
        offset: usize,
    },
    /// Press landed inside the popover body; swallow without closing.
    Swallow,
    /// Press missed the popover; the popover was closed and needs a repaint.
    Dismissed,
}

/// Key operation for the open image-panel popover text input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImagePanelKeyOp {
    Text(char),
    Backspace,
    Delete,
    Caret { forward: bool, extend: bool },
    Edge { end: bool, extend: bool },
    SelectAll,
}

/// Apply one text-input key operation to the open image popover.
pub fn apply_key_op(
    state: &mut EditorState,
    op: ImagePanelKeyOp,
    now_ms: u64,
) -> image_ops::ImageInputEffect {
    match op {
        ImagePanelKeyOp::Text(c) => image_ops::image_panel_text(state, c, now_ms),
        ImagePanelKeyOp::Backspace => image_ops::image_panel_backspace(state, now_ms),
        ImagePanelKeyOp::Delete => image_ops::image_panel_delete(state, now_ms),
        ImagePanelKeyOp::Caret { forward, extend } => {
            image_ops::image_panel_caret(state, forward, extend, now_ms)
        }
        ImagePanelKeyOp::Edge { end, extend } => {
            image_ops::image_panel_edge(state, end, extend, now_ms)
        }
        ImagePanelKeyOp::SelectAll => image_ops::image_panel_select_all(state, now_ms),
    }
}

/// Toggle Search (`generate = false`) or Generate (`generate = true`) popover,
/// invoking `on_opening_blur` before applying the toggle when opening and
/// `on_close_other_popovers` afterward.
pub fn toggle_popover(
    state: &mut EditorState,
    generate: bool,
    now_ms: u64,
    clear_drag: impl FnOnce(),
    blur_inputs: impl FnOnce(&mut EditorState),
    commit_tile_scale: impl FnOnce(&mut EditorState),
) {
    let opening = if generate {
        !state.editor_ui.image_panel.generate_open
    } else {
        !state.editor_ui.image_panel.search_open
    };
    let seed = image_ops::selected_image_seed(state, generate);
    clear_drag();
    if opening {
        blur_inputs(state);
    }
    if generate {
        image_ops::apply_image_generate_toggle(state, opening, seed, now_ms);
    } else {
        image_ops::apply_image_search_toggle(state, opening, seed, now_ms);
    }
    commit_tile_scale(state);
    image_ops::close_other_property_popovers_for_image(&mut state.editor_ui);
}

/// Handle Enter while an image popover is open. Returns `(consumed, dirty)`.
pub fn apply_send(state: &mut EditorState) -> (bool, bool) {
    if state.editor_ui.image_panel.search_open {
        image_ops::run_image_search(state);
        return (true, true);
    }
    (state.editor_ui.image_panel.generate_open, false)
}

/// Whether either the Search or Generate image popover is currently open.
pub fn popovers_open(state: &EditorState) -> bool {
    state.editor_ui.image_panel.search_open || state.editor_ui.image_panel.generate_open
}

/// Route a press against the open Search / Generate image popovers.
/// Caller must refresh `layout_scene` before calling when [`popovers_open`] is
/// `true`.
pub fn press_open_popovers(
    state: &mut EditorState,
    cached_geom: Option<&ImagePopoverInputGeometry>,
    property_rect: Rect,
    point: Point2D,
) -> ImagePopoverPressOutcome {
    use PropertyPanelAction as A;
    if let Some(panel) = PropertyPanel::for_selection(state) {
        if let Some(action) = panel.hit_test_action(property_rect, point) {
            if matches!(
                action,
                A::RunImageSearch
                    | A::SelectImageSearchResult(_)
                    | A::RunImageGenerate
                    | A::ApplyGeneratedImage
                    | A::RetryImageGenerate
                    | A::OpenImageGenSettings
                    | A::ToggleImageSearchPopover
                    | A::ToggleImageGeneratePopover
            ) {
                return ImagePopoverPressOutcome::PropertyAction(action);
            }
        }
        if let Some((kind, offset)) =
            input_flow::input_at(state, cached_geom, &panel, property_rect, point)
        {
            return ImagePopoverPressOutcome::BeginInputDrag { kind, offset };
        }
        if panel.image_popovers_contain(property_rect, point) {
            return ImagePopoverPressOutcome::Swallow;
        }
    }
    state.editor_ui.image_panel.close_popovers();
    ImagePopoverPressOutcome::Dismissed
}

/// Outcome of advancing an active image-popover input selection drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageInputDragMove {
    /// No drag was active.
    Inactive,
    /// Drag target disappeared; caller's drag state was cleared.
    Dropped,
    /// Drag updated cleanly; `dirty` indicates whether selection/caret changed.
    Handled { dirty: bool },
}

/// Advance an active image-popover input selection drag to screen `point`.
/// Calls `refresh_layout_scene` only when the cached geometry does not cover
/// the drag.
pub fn cursor_move_input_drag(
    state: &mut EditorState,
    drag_slot: &mut Option<ImageInputSelectionDrag>,
    cached_geom: Option<&ImagePopoverInputGeometry>,
    property_rect: Rect,
    point: Point2D,
    now_ms: u64,
    refresh_layout_scene: impl FnOnce(&mut EditorState),
) -> ImageInputDragMove {
    let Some(drag) = *drag_slot else {
        return ImageInputDragMove::Inactive;
    };
    let offset =
        input_flow::cached_drag_offset(state, cached_geom, drag.kind, point).or_else(|| {
            refresh_layout_scene(state);
            PropertyPanel::for_selection(state).and_then(|panel| {
                panel.image_popover_input_drag_offset_at(property_rect, drag.kind, point)
            })
        });
    let Some(focus) = offset else {
        *drag_slot = None;
        return ImageInputDragMove::Dropped;
    };
    match input_flow::drag_selection_to(state, drag, focus, now_ms) {
        Some(changed) => ImageInputDragMove::Handled { dirty: changed },
        None => ImageInputDragMove::Inactive,
    }
}
