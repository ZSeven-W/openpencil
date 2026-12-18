//! Web arm of the motion timeline panel. Layout, paint, input and every
//! state change are shared (`op_editor_ui::widgets::motion_timeline*`,
//! `op_editor_core::motion_timeline_*`); paint, press and drag call them
//! straight from their ladders. Collaboration refuses edits on the daemon
//! side, like the web host's other document writes, so there is no local
//! gate here.

use super::WidgetHost;
use op_editor_ui::widgets::canvas_paint_scene;
use op_editor_ui::widgets::motion_timeline_flow as flow;

impl WidgetHost {
    pub(in crate::widget_host) fn release_motion_timeline(&mut self) -> bool {
        let consumed = flow::release(&mut self.editor_state);
        if consumed {
            self.mark_dirty();
        }
        consumed
    }

    /// Delete / Backspace on selected timeline keyframes.
    pub(in crate::widget_host) fn delete_motion_keyframes(&mut self) -> bool {
        let deleted = flow::delete_keyframes(&mut self.editor_state);
        if deleted {
            self.mark_dirty();
        }
        deleted
    }

    /// The CSS cursor of the chrome's resize grips under `(x, y)` or held by
    /// a drag: the LayerPanel's Pages / Layers divider, then the timeline's
    /// grips. `""` hands the canvas back to the default arrow.
    pub fn resize_cursor_css(&self, x: f32, y: f32) -> &'static str {
        if self.editor_state.editor_ui.prototype.moving_label() {
            return "move";
        }
        let point = op_editor_ui::Point2D::new(x, y);
        let split = op_editor_ui::widgets::layer_split_flow::drag_cursor(&self.editor_state)
            .or_else(|| {
                self.editor_state.editor_ui.sidebar_open.then(|| {
                    op_editor_ui::widgets::layer_split_flow::cursor(
                        &self.editor_state,
                        &self.layer_panel(),
                        self.layer_panel_rect(self.last_viewport_h),
                        point,
                    )
                })?
            });
        match split {
            Some(jian_core::CursorHint::ResizeNs) => "ns-resize",
            _ => match self.motion_timeline_cursor_css(x, y) {
                "" if !self.preview_slideshow_active()
                    && self
                        .preview
                        .as_ref()
                        .is_some_and(|session| session.hovering_hotspot()) =>
                {
                    "pointer"
                }
                cursor => cursor,
            },
        }
    }

    /// The CSS cursor of the timeline's resize grips (its top edge, a
    /// strip's end) under `(x, y)` or held by a drag; `""` hands the canvas
    /// back to the default arrow.
    pub fn motion_timeline_cursor_css(&self, x: f32, y: f32) -> &'static str {
        let point = op_editor_ui::Point2D::new(x, y);
        let (vw, vh) = (self.last_viewport_w, self.last_viewport_h);
        match flow::cursor(&self.editor_state, point, vw, vh) {
            Some(jian_core::CursorHint::ResizeNs) => "ns-resize",
            Some(jian_core::CursorHint::ResizeEw) => "ew-resize",
            _ => "",
        }
    }

    /// Whether the shell must keep requesting frames: the canvas plays the
    /// motion timeline.
    pub fn motion_timeline_playing(&self) -> bool {
        canvas_paint_scene::motion_timeline_playing(&self.editor_state)
    }
}

#[cfg(test)]
#[path = "motion_timeline_host_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "layer_split_host_tests.rs"]
mod layer_split_tests;
