//! Slides-panel arm — the web host's platform tail.
//!
//! Shares the native panel's flow, but paints visible board previews directly
//! through the canvas scene painter. No second renderer, daemon round-trip,
//! document serialization or stale thumbnail cache is needed. Images and fonts
//! use the same backend resources as the main canvas.

use super::WidgetHost;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::host_scroll_slides_bridge::SlidesPanelHostExt;
use op_editor_ui::widgets::slides_panel_flow as flow;
use op_editor_ui::widgets::SlidesPanelTabs;
use op_editor_ui::{Point2D, Rect};

pub(in crate::widget_host) use flow::SlidesFrame;

impl WidgetHost {
    fn slides_panel_rect(&self, viewport_h: f32) -> Rect {
        canvas_geometry::layer_panel_rect(&self.editor_state, viewport_h)
    }

    /// The tab row, when this document shows one and the rail is open.
    pub(in crate::widget_host) fn slides_tab_row(
        &self,
        viewport_h: f32,
    ) -> Option<SlidesPanelTabs> {
        if !self.editor_state.editor_ui.sidebar_open {
            return None;
        }
        flow::tab_row(&self.editor_state, self.slides_panel_rect(viewport_h))
    }

    /// The rail rect the Layers tree gets — the whole rail, less the tab
    /// row when one shows.
    pub(in crate::widget_host) fn layers_content_rect(&self, viewport_h: f32) -> Rect {
        let panel = self.slides_panel_rect(viewport_h);
        if !self.editor_state.editor_ui.sidebar_open {
            return panel;
        }
        flow::layers_content_rect(&self.editor_state, panel)
    }

    /// Resolve the panel, or `None` when the slides tab is not on show.
    pub(in crate::widget_host) fn slides_panel_frame(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<SlidesFrame> {
        if !self.editor_state.editor_ui.sidebar_open {
            return None;
        }
        let panel = self.slides_panel_rect(viewport_h);
        self.refresh_layout_scene();
        flow::resolve_frame(
            &self.editor_state,
            &self.layout_scene,
            panel,
            viewport_w,
            viewport_h,
        )
    }

    pub(in crate::widget_host) fn paint_slides_panel(
        &self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        slides: &SlidesFrame,
    ) {
        use op_editor_ui::widgets::PaintCx;
        let desc = flow::tab_row_desc(&self.editor_state);
        let actions = flow::action_labels(
            &self.editor_state,
            flow::selected_slide_count(&self.editor_state, &slides.chips),
        );
        let mut widget = flow::widget(slides.active, &self.editor_state, &desc, actions.labels());
        widget.thumbnails_supported = true;
        let mut cx = PaintCx { backend };
        widget.paint(&mut cx, &slides.layout, &self.theme);
        self.paint_slide_thumbnails(&mut cx, slides);
        widget.paint_overlay(&mut cx, &slides.layout, &self.theme);
    }

    fn paint_slide_thumbnails(
        &self,
        cx: &mut op_editor_ui::widgets::PaintCx<'_>,
        slides: &SlidesFrame,
    ) {
        let Some(page) = self.layout_scene.active_page() else {
            return;
        };
        for (index, _) in slides.layout.visible_rows() {
            let Some(node) = slides.chips.get(index).and_then(|chip| page.find(&chip.id)) else {
                continue;
            };
            let Some(clip) = slides.layout.visible_thumb_rect(index) else {
                continue;
            };
            let thumb = slides.layout.thumb_rect(index);
            let bounds = node.bounds;
            if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
                continue;
            }
            let zoom = (thumb.size.x / bounds.size.x).min(thumb.size.y / bounds.size.y);
            let origin = Point2D::new(
                thumb.origin.x + (thumb.size.x - bounds.size.x * zoom) / 2.0
                    - bounds.origin.x * zoom,
                thumb.origin.y + (thumb.size.y - bounds.size.y * zoom) / 2.0
                    - bounds.origin.y * zoom,
            );
            cx.backend.save();
            cx.backend.clip_rect(clip);
            cx.backend
                .clip_round_rect(thumb, op_editor_ui::widgets::SLIDE_THUMB_RADIUS);
            op_editor_ui::widgets::canvas_viewport_paint::paint_node(cx, node, origin, zoom, clip);
            cx.backend.restore();
        }
    }

    /// Paint just the tab row, for the frames where the layer tree owns
    /// the rest of the rail.
    pub(in crate::widget_host) fn paint_slides_tab_row(
        &self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        tabs: &SlidesPanelTabs,
    ) {
        flow::paint_tab_row(backend, &self.editor_state, &self.theme, tabs);
    }

    pub(in crate::widget_host) fn slides_panel_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        self.slides_panel_press_shared(x, y, viewport_w, viewport_h)
    }

    pub(in crate::widget_host) fn slides_panel_hover(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> (bool, bool) {
        self.slides_panel_hover_shared(x, y, viewport_w, viewport_h)
    }

    pub(in crate::widget_host) fn slides_panel_cursor_tier(
        &mut self,
        point: Point2D,
        blocked_by_overlay: bool,
    ) -> Option<bool> {
        if blocked_by_overlay {
            return None;
        }
        let (owns, changed) =
            self.slides_panel_hover(point.x, point.y, self.last_viewport_w, self.last_viewport_h);
        owns.then_some(changed)
    }

    pub(in crate::widget_host) fn slides_panel_release(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        self.slides_panel_release_shared(viewport_w, viewport_h)
    }

    /// Up / Down after a slide click: frame the previous / next slide.
    /// Same contract as native's twin, over the last painted viewport
    /// because the keydown carries none.
    pub fn apply_slides_step(&mut self, forward: bool) -> bool {
        if self.input_active() {
            return false;
        }
        let (viewport_w, viewport_h) = (self.last_viewport_w, self.last_viewport_h);
        let Some(slides) = self.slides_panel_frame(viewport_w, viewport_h) else {
            return false;
        };
        let state = &mut self.editor_state;
        let Some(index) = flow::step(state, &slides.layout, slides.active, forward) else {
            return false;
        };
        if let Some(chip) = slides.chips.get(index) {
            self.frame_slide_board(&chip.id, viewport_w, viewport_h);
        }
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn frame_slide_board(
        &mut self,
        board_id: &str,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;
        self.frame_slide_board_shared(board_id, viewport_w, viewport_h);
    }

    pub(in crate::widget_host) fn slides_panel_scroll(
        &mut self,
        point: Point2D,
        delta_y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<bool> {
        self.slides_panel_scroll_shared(point, delta_y, viewport_w, viewport_h)
    }
}

#[cfg(test)]
#[path = "slides_panel_tests.rs"]
mod slides_panel_tests;

#[cfg(test)]
#[path = "slides_panel_paint_tests.rs"]
mod slides_panel_paint_tests;
