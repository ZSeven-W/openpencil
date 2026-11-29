//! Mouse selection for Search / Generate popover text inputs.
//!
//! The state walk lives in the shared
//! `op_editor_ui::widgets::image_popover_input_flow` (the native twin
//! drives the same functions); this file only threads the host's geometry
//! cache + active drag through it.

use super::WidgetHost;
use op_editor_ui::widgets::image_panel_flow::{self as panel_flow, ImageInputDragMove};
use op_editor_ui::widgets::image_popover_input_flow as input_flow;
use op_editor_ui::widgets::property_panel_image_assets::ImagePopoverInputKind;
use op_editor_ui::{Point2D, Rect};

pub(in crate::widget_host) type ImageInputSelectionDragState = input_flow::ImageInputSelectionDrag;

impl WidgetHost {
    pub(in crate::widget_host) fn cached_image_input_caret_rect(&self) -> Option<Rect> {
        input_flow::cached_caret_rect(&self.editor_state, self.image_input_geometry.as_ref())
    }

    pub(in crate::widget_host) fn begin_image_input_selection_drag(
        &mut self,
        kind: ImagePopoverInputKind,
        offset: usize,
    ) -> bool {
        let Some(drag) = input_flow::begin_selection_drag(
            &mut self.editor_state,
            kind,
            offset,
            self.shift_held,
            self.now_ms,
        ) else {
            return false;
        };
        self.image_input_selection_drag = Some(drag);
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn apply_image_input_selection_drag_cursor_move(
        &mut self,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(drag) = self.image_input_selection_drag else {
            return false;
        };
        let point = Point2D::new(x, y);
        if input_flow::cached_drag_offset(
            &self.editor_state,
            self.image_input_geometry.as_ref(),
            drag.kind,
            point,
        )
        .is_none()
        {
            self.refresh_layout_scene();
        }
        let rect = op_editor_ui::widgets::press_flow::property_panel_rect(
            &self.editor_state,
            self.last_viewport_w,
            self.last_viewport_h,
        );
        match panel_flow::cursor_move_input_drag(
            &mut self.editor_state,
            &mut self.image_input_selection_drag,
            self.image_input_geometry.as_ref(),
            rect,
            point,
            self.now_ms,
            |_| {},
        ) {
            ImageInputDragMove::Handled { dirty } => {
                if dirty {
                    self.mark_dirty();
                }
                true
            }
            ImageInputDragMove::Inactive | ImageInputDragMove::Dropped => false,
        }
    }

    #[cfg(test)]
    pub(in crate::widget_host) fn drag_image_input_selection_to(
        &mut self,
        drag: ImageInputSelectionDragState,
        focus: usize,
    ) -> bool {
        let Some(changed) =
            input_flow::drag_selection_to(&mut self.editor_state, drag, focus, self.now_ms)
        else {
            return false;
        };
        if changed {
            self.mark_dirty();
        }
        true
    }

    pub(in crate::widget_host) fn clear_image_input_selection_drag(&mut self) {
        self.image_input_selection_drag = None;
    }
}
