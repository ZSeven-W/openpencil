//! Shared Component-Browser floating panel press transition flow.
//!
//! Single-sources the `ComponentBrowserHit` state mutations previously
//! duplicated across `op-host-native` and `op-host-web`.

use op_editor_core::EditorState;

use crate::widgets::{ComponentBrowserHit, ComponentBrowserPanel};
use crate::{Point2D, Rect};

/// Host-side action requested after [`apply_press`] processes a hit inside the
/// Component-Browser panel.
#[derive(Debug, Clone, PartialEq)]
pub enum ComponentBrowserOutcome {
    /// Press missed the panel; continue down the hit-test stack.
    Miss,
    /// State mutated in-place; host marks dirty and consumes the press.
    Consumed,
    /// Host begins a panel header drag with `(grab_dx, grab_dy)`.
    StartDrag { grab_dx: f32, grab_dy: f32 },
    /// Host checks collaboration mutation gating and queues component insert.
    InsertComponent {
        kit_id: String,
        component_id: String,
    },
    /// Blank click inside the panel; host blurs focused chrome text inputs.
    BlurInputs,
}

/// Hit-test and apply the pure state transitions for a press on the floating
/// Component-Browser panel.
pub fn apply_press(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> ComponentBrowserOutcome {
    let Some((hit, pressed_button)) = ComponentBrowserPanel::for_editor(state).and_then(|panel| {
        Some((
            panel.hit_test(panel_rect, point)?,
            panel.hover_at(panel_rect, point),
        ))
    }) else {
        return ComponentBrowserOutcome::Miss;
    };
    if let Some(button) = pressed_button {
        state.editor_ui.pressed_button =
            Some(op_editor_core::ButtonPressTarget::ComponentBrowser(button));
    }
    match hit {
        ComponentBrowserHit::Close => {
            let ui = &mut state.editor_ui;
            ui.component_browser_open = false;
            ui.component_browser_hover = None;
            ui.component_browser_kit_picker_open = false;
            ui.component_browser_confirm_delete_kit = None;
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::ExportKit => {
            state.editor_ui.component_browser_kit_request =
                Some(op_editor_core::KitIoRequest::Export);
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::ImportKit => {
            state.editor_ui.component_browser_kit_request =
                Some(op_editor_core::KitIoRequest::Import);
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::ToggleKitPicker => {
            state.editor_ui.component_browser_kit_picker_open =
                !state.editor_ui.component_browser_kit_picker_open;
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::SelectKitFilter(kit_id) => {
            let ui = &mut state.editor_ui;
            ui.component_browser_kit_id = kit_id;
            ui.component_browser_kit_picker_open = false;
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::RequestDeleteKit(kit_id) => {
            state.editor_ui.component_browser_confirm_delete_kit = Some(kit_id);
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::ConfirmDeleteKit(kit_id) => {
            let _ = state.remove_kit(&kit_id);
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::CancelDeleteKit => {
            state.editor_ui.component_browser_confirm_delete_kit = None;
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::DragHeader => ComponentBrowserOutcome::StartDrag {
            grab_dx: point.x - panel_rect.origin.x,
            grab_dy: point.y - panel_rect.origin.y,
        },
        ComponentBrowserHit::SelectCategory(cat) => {
            state.editor_ui.component_browser_category = cat;
            ComponentBrowserOutcome::Consumed
        }
        ComponentBrowserHit::InsertComponent(kit_id, component_id) => {
            ComponentBrowserOutcome::InsertComponent {
                kit_id,
                component_id,
            }
        }
        ComponentBrowserHit::Inside => ComponentBrowserOutcome::BlurInputs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_panel_returns_miss() {
        let mut state = EditorState::starter();
        let rect = Rect::xywh(100.0, 100.0, 320.0, 480.0);
        assert_eq!(
            apply_press(&mut state, rect, Point2D::new(120.0, 120.0)),
            ComponentBrowserOutcome::Miss
        );
    }
}
