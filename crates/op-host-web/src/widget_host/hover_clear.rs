//! Hover bookkeeping on the web `WidgetHost` — LayerPanel row hover plus
//! the "clear everything under this overlay" ladder that keeps a floating
//! panel from lighting up the chrome beneath it.
//!
//! Split out of the `widget_host.rs` spine to keep it under the repo's
//! 800-line cap.

use super::*;
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::hover_clear_flow as hover_clear;

impl WidgetHost {
    pub fn update_layer_hover(&mut self, x: f32, y: f32, viewport_h: f32) -> bool {
        use op_editor_ui::widgets::TOP_BAR_HEIGHT;
        let sidebar_open = self.editor_state.editor_ui.sidebar_open;
        let panel_w = self.editor_state.editor_ui.layer_panel_width;
        let blocked_by_overlay = self
            .chat_model_picker_rect(self.last_viewport_w, viewport_h)
            .is_some()
            || self.over_topmost_panel(x, y, self.last_viewport_w, viewport_h)
            || self.over_dropdown_overlay(x, y, self.last_viewport_w, viewport_h);
        let changed = if sidebar_open
            && !blocked_by_overlay
            && y >= TOP_BAR_HEIGHT
            && x >= 0.0
            && x <= panel_w
        {
            self.refresh_layout_scene();
            let layer_rect = self.layer_panel_rect(viewport_h);
            let panel = self.layer_panel();
            hover_clear::apply_layer_panel_hover(
                &mut self.editor_state,
                Some((&panel, layer_rect, Point2D::new(x, y))),
            )
        } else {
            hover_clear::apply_layer_panel_hover(&mut self.editor_state, None)
        };
        if changed {
            self.mark_dirty();
        }
        changed
    }

    pub(in crate::widget_host) fn clear_layer_panel_hover(&mut self) -> bool {
        let changed = hover_clear::clear_layer_panel_hover(&mut self.editor_state);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    pub(in crate::widget_host) fn clear_hover_below_chat_model_picker(&mut self) -> bool {
        self.clear_lower_overlay_hover_impl(false)
    }

    pub(in crate::widget_host) fn clear_hover_below_topmost_panel(&mut self) -> bool {
        self.clear_lower_overlay_hover_impl(true)
    }

    pub(in crate::widget_host) fn clear_hover_below_collab_panel(&mut self) -> bool {
        let changed = hover_clear::clear_hover_below_collab_panel(&mut self.editor_state, false);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    pub(in crate::widget_host) fn clear_hover_below_chat_panel(&mut self) -> bool {
        let changed = hover_clear::clear_hover_below_chat_panel(&mut self.editor_state, false);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    pub(in crate::widget_host) fn clear_chat_and_lower_hover(&mut self) -> bool {
        let changed = hover_clear::clear_chat_and_lower_hover(&mut self.editor_state, false);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    fn clear_lower_overlay_hover_impl(&mut self, clear_chat_model_picker: bool) -> bool {
        let changed = hover_clear::clear_lower_overlay_hover(
            &mut self.editor_state,
            clear_chat_model_picker,
            false,
            true,
        );
        if changed {
            self.mark_dirty();
        }
        changed
    }
}
