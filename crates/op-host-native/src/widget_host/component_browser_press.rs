//! Component-Browser panel press dispatch — thin native adapter over
//! `op_editor_ui::widgets::component_browser_flow`.

use op_editor_ui::widgets::component_browser_flow::{self, ComponentBrowserOutcome};
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::Point2D;

use super::{ComponentBrowserDragState, WidgetHostNative};

impl WidgetHostNative {
    /// Dispatch a press inside the floating Component-Browser panel.
    pub(in crate::widget_host) fn dispatch_component_browser_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let Some(panel_rect) = self.component_browser_panel_rect(viewport_width, viewport_height)
        else {
            return false;
        };
        match component_browser_flow::apply_press(
            &mut self.editor_state,
            panel_rect,
            Point2D::new(x, y),
        ) {
            ComponentBrowserOutcome::Miss => return false,
            ComponentBrowserOutcome::Consumed => {}
            ComponentBrowserOutcome::StartDrag { grab_dx, grab_dy } => {
                self.component_browser_drag = Some(ComponentBrowserDragState { grab_dx, grab_dy });
            }
            ComponentBrowserOutcome::InsertComponent {
                kit_id,
                component_id,
            } => {
                if !self.collab_allows_document_mutation(
                    op_editor_core::CollabDocumentMutation::Unsupported(
                        op_editor_core::CollabUnsupportedFeature::UIKit,
                    ),
                ) {
                    return true;
                }
                self.editor_state.editor_ui.component_browser_pending_insert =
                    Some((kit_id, component_id));
            }
            ComponentBrowserOutcome::BlurInputs => {
                self.blur_text_inputs_on_blank_press();
            }
        }
        self.mark_dirty();
        true
    }
}
