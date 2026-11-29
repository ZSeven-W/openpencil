//! Left-rail painting (slides navigator / Pages + Layers tree) — split
//! out of `paint.rs` for the 800-line ceiling.

use super::WidgetHostNative;
use op_editor_ui::RenderBackend;

impl WidgetHostNative {
    /// The left rail (slides navigator, Pages + Layers tree, or the
    /// Chat tab's column). Painted BEFORE the canvas on the desktop
    /// (the rail pushes the canvas) and AFTER it in mobile layout (the
    /// rail overlays the canvas).
    pub(in crate::widget_host) fn paint_left_rail(
        &mut self,
        frame: &mut dyn RenderBackend,
        viewport_width: f32,
        viewport_height: f32,
    ) {
        // 3. The visible left rail — either a persistent sidebar or the
        //    open touch Layers sheet, and never while presenting. It shows
        //    the deck's slides navigator (which OWNS the rail when it is
        //    on show), the Chat tab's column (the pinned chat paints over
        //    it in the ordinary chat pass, but the rail keeps its card
        //    behind the panel and the tab row on top), or the Pages +
        //    Layers tree.
        let presenting = self.preview_slideshow_active();
        let rail_open = self.left_rail_visible() && !presenting;
        let slides_panel = if rail_open {
            self.slides_panel_frame(viewport_width, viewport_height)
        } else {
            None
        };
        if let Some(slides) = &slides_panel {
            self.paint_slides_panel(frame, slides);
        }
        // The Chat tab owns the rail's BODY — there is no layer tree to
        // paint under the pinned chat, but the rail still paints its
        // card (the chat panel draws over it at the ordinary chat pass)
        // and its tab row, which is how the user gets back.
        let chat_owns_rail = rail_open
            && slides_panel.is_none()
            && op_editor_ui::widgets::slides_panel_flow::chat_tab_active(&self.editor_state);
        if chat_owns_rail {
            let panel = self.layers_content_rect(viewport_width, viewport_height);
            frame.fill_rect(panel, self.theme.card);
            // The dock always shows the EXPANDED chat — a minimized bar
            // carried in from a floating session has no working expand
            // affordance while pinned, so reconcile here exactly like
            // the workspace chrome paint does.
            if self.editor_state.chat.is_minimized() {
                self.editor_state.chat.expand();
            }
            if let Some(tabs) = self.slides_tab_row(viewport_width, viewport_height) {
                self.paint_slides_tab_row(frame, &tabs);
            }
        }
        if rail_open && slides_panel.is_none() && !chat_owns_rail {
            // Compute the active drop target so the panel can paint
            // the drop-indicator line during a drag-to-reorder.
            // The rail is the tab row's leftovers when a tab row shows,
            // so paint and hit-test both start from the same rect.
            let layer_panel_rect = self.layers_content_rect(viewport_width, viewport_height);
            let drag_info = self
                .layer_drag
                .as_ref()
                .map(|d| (&d.source, d.active, d.current_x, d.current_y));
            op_editor_ui::widgets::host_scene_home_flow::paint_layer_panel_shared(
                frame,
                &mut self.editor_state,
                &self.layout_scene,
                layer_panel_rect,
                self.layer_panel_owner,
                self.now_ms,
                drag_info,
            );
            // The tab row heads the rail in BOTH tabs — it is how the
            // user gets back to the slides — so it paints over the
            // layer tree's own card background here.
            if let Some(tabs) = self.slides_tab_row(viewport_width, viewport_height) {
                self.paint_slides_tab_row(frame, &tabs);
            }
        }
    }

    /// One hard edge between the rail and the canvas.
    ///
    /// Painted AFTER the pinned chat, not at the end of the rail pass:
    /// the chat fills the rail's body with its own ground, which buried
    /// everything below the tab row and left the rule stopping halfway
    /// down. The rail's card and the canvas ground are close enough in
    /// the light theme that the seam read as a smudge without it.
    pub(in crate::widget_host) fn paint_rail_canvas_edge(
        &mut self,
        frame: &mut dyn RenderBackend,
        viewport_height: f32,
    ) {
        if !self.editor_state.editor_ui.sidebar_open
            || self.editor_state.editor_ui.touch_chrome()
            || self.editor_state.editor_ui.preview.mode
            // A drawer paints its own edge; the rail's would float over
            // the full-width canvas.
            || self.editor_state.editor_ui.workspace_drawer_active()
        {
            return;
        }
        let panel = op_editor_ui::widgets::host_canvas_geometry::layer_panel_rect(
            &self.editor_state,
            viewport_height,
        );
        frame.fill_rect(
            op_editor_ui::Rect::xywh(
                panel.origin.x + panel.size.x - 1.0,
                panel.origin.y,
                1.0,
                panel.size.y,
            ),
            self.theme.border,
        );
    }
}
