//! Shared floating-panel hover and chrome-press helpers for native and web
//! widget hosts.
//!
//! Single-sources hover tracking for Design-MD, Scene-Template Center, Prompt
//! Center, Component Browser, Icon Picker, Collaboration, and Variables panels,
//! plus StatusBar, Toolbar, and chat-model-picker overlay click probes.

use op_editor_core::host_press_transitions as core_press;
use op_editor_core::{ButtonPressTarget, EditorState, StatusBarButton, Tool};

use crate::widgets::component_browser_panel::ComponentBrowserPanel;
use crate::widgets::design_md_panel::DesignMdPanel;
use crate::widgets::icon_picker_panel::IconPickerPanel;
use crate::widgets::variables_panel::VariablesPanel;
use crate::widgets::{
    AIChatPlaceholder, CollabPanel, StatusBar, Toolbar, ToolbarAction, ToolbarHit,
};
use crate::{Point2D, Rect};

/// Outcome of hovering a floating panel against `point`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatingHoverOutcome {
    /// Point is inside the panel (caller clears lower hover and claims move).
    Claimed { dirty: bool },
    /// Point is outside the panel, but its hover highlight cleared/changed.
    OutsideChanged,
    /// Point is outside the panel and hover state did not change.
    OutsideUnchanged,
}

/// Update Design-MD panel hover for `point`.
pub fn hover_design_md(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> FloatingHoverOutcome {
    let new_hover = DesignMdPanel::for_editor(state).and_then(|p| p.hover_at(panel_rect, point));
    let mut dirty = new_hover != state.editor_ui.design_md_panel.hover;
    if dirty {
        state.editor_ui.design_md_panel.hover = new_hover;
    }
    if panel_rect.contains(point) {
        if state.editor_ui.prompt_center.hover.take().is_some() {
            dirty = true;
        }
        return FloatingHoverOutcome::Claimed { dirty };
    }
    if dirty {
        FloatingHoverOutcome::OutsideChanged
    } else {
        FloatingHoverOutcome::OutsideUnchanged
    }
}

/// Update Scene-Template Center hover for `point`.
pub fn hover_scene_template(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> FloatingHoverOutcome {
    let (owns, dirty) =
        crate::widgets::press_flow::hover_scene_template_center(state, panel_rect, point);
    if owns {
        FloatingHoverOutcome::Claimed { dirty }
    } else if dirty {
        FloatingHoverOutcome::OutsideChanged
    } else {
        FloatingHoverOutcome::OutsideUnchanged
    }
}

/// Update Prompt Center hover for `point`.
pub fn hover_prompt_center(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> FloatingHoverOutcome {
    let (owns, mut dirty) =
        crate::widgets::cursor_hover_flow::prompt_center_hover(state, panel_rect, point);
    if owns {
        if state.editor_ui.component_browser_hover.take().is_some() {
            dirty = true;
        }
        return FloatingHoverOutcome::Claimed { dirty };
    }
    if dirty {
        FloatingHoverOutcome::OutsideChanged
    } else {
        FloatingHoverOutcome::OutsideUnchanged
    }
}

/// Update Component-Browser panel hover for `point`.
pub fn hover_component_browser(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> FloatingHoverOutcome {
    let new_hover =
        ComponentBrowserPanel::for_editor(state).and_then(|p| p.hover_at(panel_rect, point));
    let dirty = new_hover != state.editor_ui.component_browser_hover;
    if dirty {
        state.editor_ui.component_browser_hover = new_hover;
    }
    if panel_rect.contains(point) {
        FloatingHoverOutcome::Claimed { dirty }
    } else if dirty {
        FloatingHoverOutcome::OutsideChanged
    } else {
        FloatingHoverOutcome::OutsideUnchanged
    }
}

/// Update Icon-Picker panel hover for `point`.
pub fn hover_icon_picker(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> FloatingHoverOutcome {
    let new_hover = IconPickerPanel::for_editor(state).and_then(|p| p.hover_at(panel_rect, point));
    let dirty = new_hover != state.editor_ui.icon_picker.hover;
    if dirty {
        state.editor_ui.icon_picker.hover = new_hover;
    }
    if panel_rect.contains(point) {
        FloatingHoverOutcome::Claimed { dirty }
    } else if dirty {
        FloatingHoverOutcome::OutsideChanged
    } else {
        FloatingHoverOutcome::OutsideUnchanged
    }
}

/// Update Collaboration panel hover for `point` given its resolved `panel_rect`.
pub fn hover_collab_panel(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> Option<FloatingHoverOutcome> {
    let panel = CollabPanel::for_editor_ui(&state.editor_ui)?;
    let new_hover = panel.hover_at(panel_rect, point);
    let dirty = new_hover != state.editor_ui.collab.panel.hover;
    if dirty {
        state.editor_ui.collab.panel.hover = new_hover;
    }
    Some(if panel_rect.contains(point) {
        FloatingHoverOutcome::Claimed { dirty }
    } else if dirty {
        FloatingHoverOutcome::OutsideChanged
    } else {
        FloatingHoverOutcome::OutsideUnchanged
    })
}

/// Update Variables panel hover for `point`.
pub fn hover_variables_panel(
    state: &mut EditorState,
    panel_rect: Option<Rect>,
    point: Point2D,
    now_ms: u64,
) -> FloatingHoverOutcome {
    if let Some(rect) = panel_rect {
        if rect.contains(point) {
            let new_hover = VariablesPanel::for_editor_at(state, now_ms).hover_at(rect, point);
            let dirty = new_hover != state.editor_ui.variables_panel_hover;
            if dirty {
                state.editor_ui.variables_panel_hover = new_hover;
            }
            return FloatingHoverOutcome::Claimed { dirty };
        }
    }
    if state.editor_ui.variables_panel_hover.take().is_some() {
        FloatingHoverOutcome::OutsideChanged
    } else {
        FloatingHoverOutcome::OutsideUnchanged
    }
}

/// Result of checking a press against the StatusBar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBarPressOutcome {
    ZoomToFit,
    ZoomOut,
    ZoomIn,
    Handled,
}

/// Hit-test and apply a StatusBar press, recording `pressed_button` and
/// toggling the motion timeline directly when clicked.
pub fn press_status_bar(
    state: &mut EditorState,
    rect: Rect,
    point: Point2D,
) -> Option<StatusBarPressOutcome> {
    let bar = StatusBar::for_editor(state);
    let hit = bar.control_at(rect, point);
    if state.editor_ui.prototype.menu_open && hit.is_none() {
        if !bar.contains(rect, point) {
            state.editor_ui.prototype.menu_open = false;
        }
        return Some(StatusBarPressOutcome::Handled);
    }
    let btn = hit?;
    let was_open = std::mem::take(&mut state.editor_ui.prototype.menu_open);
    state.editor_ui.pressed_button = Some(ButtonPressTarget::StatusBar(btn));
    Some(match btn {
        StatusBarButton::Connections => {
            state.editor_ui.toggle_prototype_connections();
            StatusBarPressOutcome::Handled
        }
        StatusBarButton::ConnectionMenu => {
            state.editor_ui.prototype.menu_open = !was_open;
            StatusBarPressOutcome::Handled
        }
        StatusBarButton::ScaleFlowLabels => {
            state.editor_ui.scale_flow_labels = !state.editor_ui.scale_flow_labels;
            state.editor_ui.prototype.menu_open = true;
            StatusBarPressOutcome::Handled
        }
        StatusBarButton::ShowJumps
        | StatusBarButton::ShowNotes
        | StatusBarButton::ShowAll
        | StatusBarButton::HideAll => {
            use op_editor_core::prototype::ConnectionVisibility;
            let mut visibility = state.editor_ui.connection_visibility();
            match btn {
                StatusBarButton::ShowJumps => visibility.jumps = !visibility.jumps,
                StatusBarButton::ShowNotes => visibility.notes = !visibility.notes,
                StatusBarButton::ShowAll => visibility = ConnectionVisibility::ALL,
                _ => visibility = ConnectionVisibility::NONE,
            }
            state.editor_ui.set_connection_visibility(visibility);
            state.editor_ui.prototype.menu_open =
                matches!(btn, StatusBarButton::ShowJumps | StatusBarButton::ShowNotes);
            StatusBarPressOutcome::Handled
        }
        StatusBarButton::Search => StatusBarPressOutcome::ZoomToFit,
        StatusBarButton::ZoomOut => StatusBarPressOutcome::ZoomOut,
        StatusBarButton::ZoomIn => StatusBarPressOutcome::ZoomIn,
        StatusBarButton::Timeline => {
            state.toggle_motion_timeline();
            StatusBarPressOutcome::Handled
        }
    })
}

/// Result of checking a press against the left Toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarPressOutcome {
    SetTool(Tool),
    Action(ToolbarAction),
    ShapePickerToggled,
}

/// Hit-test the Toolbar, set `pressed_button`, and handle shape-picker toggle.
pub fn press_toolbar(
    state: &mut EditorState,
    toolbar_rect: Rect,
    point: Point2D,
) -> Option<ToolbarPressOutcome> {
    let toolbar = Toolbar::for_editor(state);
    let hit = toolbar.hit_test(toolbar_rect, point)?;
    state.editor_ui.pressed_button = Some(ButtonPressTarget::Toolbar(
        crate::widgets::editor_state_ext::toolbar_hover(hit),
    ));
    Some(match hit {
        ToolbarHit::Tool(tool) => ToolbarPressOutcome::SetTool(tool),
        ToolbarHit::Action(action) => ToolbarPressOutcome::Action(action),
        ToolbarHit::ToggleShapePicker => {
            core_press::toggle_shape_picker(&mut state.editor_ui);
            ToolbarPressOutcome::ShapePickerToggled
        }
    })
}

/// Result of probing the floating chat model picker overlay before lower rails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatModelPickerOverlayProbe {
    /// Picker is closed or `point` is outside the picker bounds.
    NotClaimed,
    /// Chat rect disappeared while picker was open; picker was closed and needs repaint.
    ClosedStale,
    /// `point` landed inside the visible model picker; route through `apply_click`.
    DispatchClick,
}

/// Probe whether `point` belongs to the open chat model picker overlay.
pub fn probe_chat_model_picker_overlay(
    state: &mut EditorState,
    chat_rect: Option<Rect>,
    point: Point2D,
) -> ChatModelPickerOverlayProbe {
    if !state.editor_ui.chat_model_picker.open {
        return ChatModelPickerOverlayProbe::NotClaimed;
    }
    let Some(rect) = chat_rect else {
        state.editor_ui.close_chat_model_picker();
        return ChatModelPickerOverlayProbe::ClosedStale;
    };
    let over_picker = AIChatPlaceholder::from_editor(state)
        .model_picker_bounds(rect)
        .is_some_and(|picker| picker.contains(point));
    if over_picker {
        ChatModelPickerOverlayProbe::DispatchClick
    } else {
        ChatModelPickerOverlayProbe::NotClaimed
    }
}
