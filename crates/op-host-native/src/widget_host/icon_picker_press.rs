//! Icon-picker panel press dispatch — thin native adapter over
//! `op_editor_ui::widgets::icon_picker_flow`.

use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::icon_picker_flow::{self, IconPickerPressOutcome};
use op_editor_ui::Point2D;

use super::{IconPickerDragState, WidgetHostNative};

impl WidgetHostNative {
    pub(in crate::widget_host) fn dispatch_icon_picker_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let Some(panel_rect) = self.icon_picker_panel_rect(viewport_width, viewport_height) else {
            return false;
        };
        match icon_picker_flow::apply_press(&mut self.editor_state, panel_rect, Point2D::new(x, y))
        {
            IconPickerPressOutcome::Miss => return false,
            IconPickerPressOutcome::Consumed => {}
            IconPickerPressOutcome::StartDrag { grab_dx, grab_dy } => {
                self.icon_picker_drag = Some(IconPickerDragState { grab_dx, grab_dy });
            }
            IconPickerPressOutcome::SelectIcon {
                collection,
                name,
                replace_selection,
                feature,
            } => {
                if !self.collab_allows_document_mutation(
                    op_editor_core::CollabDocumentMutation::Unsupported(feature),
                ) {
                    return true;
                }
                let (_cx0, _cy0, cw, ch) = self.canvas_region(viewport_width, viewport_height);
                if icon_picker_flow::apply_select_icon(
                    &mut self.editor_state,
                    &collection,
                    &name,
                    replace_selection,
                    cw,
                    ch,
                ) {
                    self.mark_dirty();
                }
            }
            IconPickerPressOutcome::BlurInputs => {
                self.blur_text_inputs_on_blank_press();
            }
        }
        self.mark_dirty();
        true
    }
}
