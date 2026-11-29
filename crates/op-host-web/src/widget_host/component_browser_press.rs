//! Component-Browser panel press dispatch — thin web adapter over
//! `op_editor_ui::widgets::component_browser_flow`.
//!
//! Insert requests raise the same `component_browser_pending_insert`
//! flag as native; the web host drains it synchronously right after
//! the press (it has no per-frame runner drain like the desktop loop).

use op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt;

use super::WidgetHost;

impl WidgetHost {
    /// Dispatch a press inside the floating Component-Browser panel.
    pub(in crate::widget_host) fn dispatch_component_browser_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.dispatch_component_browser_press_shared(x, y, viewport_width, viewport_height)
    }

    /// Drain a queued Component-Browser insert: place the chosen UIKit
    /// component at the viewport's centre and instantiate it.
    pub(in crate::widget_host) fn drain_component_browser_insert(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let Some((kit_id, comp_id)) = self
            .editor_state
            .editor_ui
            .component_browser_pending_insert
            .take()
        else {
            return false;
        };
        let dims = self
            .editor_state
            .ui_kits
            .iter()
            .find(|k| k.id == kit_id)
            .and_then(|k| k.components.iter().find(|c| c.id == comp_id))
            .map(|c| (c.width as f64, c.height as f64));
        let Some((cw_comp, ch_comp)) = dims else {
            return false;
        };
        let doc = op_editor_ui::widgets::host_canvas_geometry::canvas_centre_doc_point(
            &self.editor_state,
            viewport_w,
            viewport_h,
        );
        let dx = doc.x as f64 - cw_comp / 2.0;
        let dy = doc.y as f64 - ch_comp / 2.0;
        if self
            .editor_state
            .instantiate_kit_component(&kit_id, &comp_id, dx, dy)
            .is_some()
        {
            self.mark_dirty();
            true
        } else {
            false
        }
    }
}
