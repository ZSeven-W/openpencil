//! App-mode screen-switcher pill row — thin native adapter over
//! `op_editor_ui::widgets::host_picker_bridge`.

use op_editor_ui::widgets::host_picker_bridge as picker;
use op_editor_ui::{Point2D, Rect, RenderBackend};

impl super::WidgetHostNative {
    pub(crate) fn paint_screen_switcher(
        &self,
        frame_backend: &mut dyn RenderBackend,
        canvas_rect: Rect,
    ) {
        let Some(session) = self.preview.as_ref().filter(|s| s.is_app_mode()) else {
            return;
        };
        let entries = session.screen_switcher_entries();
        picker::paint_screen_switcher_free(
            &self.editor_state,
            &self.theme,
            frame_backend,
            canvas_rect,
            &entries,
            session.current_screen_index(),
        );
    }

    pub(crate) fn screen_switcher_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let Some(count) = self
            .preview
            .as_ref()
            .filter(|s| s.is_app_mode())
            .map(|s| s.screen_switcher_entries().len())
        else {
            return false;
        };
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        picker::screen_switcher_press_free(
            &mut self.editor_state,
            canvas,
            count,
            Point2D::new(x, y),
        )
    }

    pub(crate) fn screen_switcher_release(&mut self) -> bool {
        let entries = self
            .preview
            .as_ref()
            .map(|s| s.screen_switcher_entries())
            .unwrap_or_default();
        let Some(path) = picker::screen_switcher_release_free(&mut self.editor_state, &entries)
        else {
            return false;
        };
        if let (Some(path), Some(session)) = (path, self.preview.as_ref()) {
            session.navigate_to_screen(&path);
        }
        self.mark_dirty();
        true
    }

    pub(crate) fn screen_switcher_hover(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        let Some(session) = self.preview.as_ref() else {
            return;
        };
        if !session.is_app_mode() {
            if self
                .editor_state
                .editor_ui
                .preview
                .screen_switcher_hover
                .take()
                .is_some()
            {
                self.mark_dirty();
            }
            return;
        }
        let count = session.screen_switcher_entries().len();
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        if picker::screen_switcher_hover_free(
            &mut self.editor_state,
            canvas,
            count,
            Point2D::new(x, y),
        ) {
            self.mark_dirty();
        }
    }
}
