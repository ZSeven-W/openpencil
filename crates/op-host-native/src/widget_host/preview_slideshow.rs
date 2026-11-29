//! Deck slideshow arm of Preview (Play) mode.
//!
//! Previewing a deck presents it: one board filling the viewport, the rest
//! of the canvas backdrop, arrow keys to move. The decision of WHETHER to
//! present, which boards there are, and where the presenter is in the deck
//! all live in `op_editor_core::preview_slideshow`; this file is the
//! platform arm — camera, paint, and the key forwarding.
//!
//! It reuses the existing preview pipeline rather than adding a second one:
//! the board is framed by the shared viewport fit math, and painted by
//! `PreviewSession::paint_scene`, the same painter every other preview uses.
//! The only thing this adds is a clip to the board's own rect, which is what
//! makes the neighbouring boards disappear and the surround read as a
//! letterbox.

use super::input::NODE_DRAG_THRESHOLD_PX;
use super::*;
use op_editor_ui::widgets::preview_slideshow_flow::{
    self as slideshow_flow, SlideshowBoardRelease, SlideshowToolbarRelease,
};
use op_editor_ui::Point2D;

#[cfg(test)]
use slideshow_flow::board_screen_rect;

impl WidgetHostNative {
    /// Whether preview is currently presenting a deck.
    pub fn preview_slideshow_active(&self) -> bool {
        self.preview.is_some() && self.editor_state.preview_slideshow().is_some()
    }

    /// Start the slideshow if the document entering preview is a deck, and
    /// frame its first board. Returns whether a slideshow began.
    pub(in crate::widget_host) fn begin_slideshow_if_deck(
        &mut self,
        canvas_size: (f32, f32),
    ) -> bool {
        if !slideshow_flow::begin_slideshow_state(&mut self.editor_state) {
            return false;
        }
        self.clear_device_preview_state();
        self.preview_mode_transition = None;
        self.frame_slideshow_board(canvas_size);
        true
    }

    /// Fit the board on screen into the canvas region, centred. Returns
    /// whether the camera moved.
    pub(in crate::widget_host) fn frame_slideshow_board(
        &mut self,
        canvas_size: (f32, f32),
    ) -> bool {
        let Some(board) = self.slideshow_board_scene_rect() else {
            return false;
        };
        let moved =
            slideshow_flow::frame_slideshow_board(&mut self.editor_state, board, canvas_size);
        if moved {
            self.mark_dirty();
        }
        moved
    }

    /// Scene-space rect of the board being presented.
    fn slideshow_board_scene_rect(&self) -> Option<Rect> {
        let session = self.preview.as_ref()?;
        let board = self.editor_state.preview_slideshow()?.current_board()?;
        session.root_scene_rect(board)
    }

    /// Move the presentation one board forward (`1`) or back (`-1`).
    pub fn preview_slideshow_step(&mut self, delta: i32) -> bool {
        if !slideshow_flow::step_slideshow(&mut self.editor_state, self.preview.is_some(), delta) {
            return false;
        }
        self.mark_dirty();
        true
    }

    /// Paint the board on screen, letterboxed, plus the slide counter.
    pub(crate) fn paint_slideshow(
        &self,
        frame_backend: &mut dyn op_editor_ui::RenderBackend,
        canvas_rect: Rect,
    ) {
        let Some(session) = self.preview.as_ref() else {
            return;
        };
        let board = self.slideshow_board_scene_rect();
        let pan = (
            self.editor_state.viewport.pan_x,
            self.editor_state.viewport.pan_y,
        );
        let zoom = self.editor_state.viewport.zoom;
        let now_ms = self.now_ms;
        slideshow_flow::paint_slideshow(
            frame_backend,
            &self.editor_state,
            &self.theme,
            canvas_rect,
            board,
            |backend| session.paint_scene(backend, canvas_rect, pan, zoom, now_ms),
        );
    }

    pub(in crate::widget_host) fn slideshow_toolbar_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        if !slideshow_flow::toolbar_press(
            &mut self.editor_state,
            canvas,
            Point2D::new(x, y),
            &mut self.slideshow_cursor,
        ) {
            return false;
        }
        self.mark_dirty();
        true
    }

    pub(crate) fn slideshow_toolbar_hover(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        if slideshow_flow::toolbar_hover(
            &mut self.editor_state,
            canvas,
            Point2D::new(x, y),
            &mut self.slideshow_cursor,
        ) {
            self.mark_dirty();
        }
    }

    pub(in crate::widget_host) fn slideshow_toolbar_release(&mut self) -> bool {
        let Some(outcome) = slideshow_flow::toolbar_release(&mut self.editor_state) else {
            return false;
        };
        match outcome {
            SlideshowToolbarRelease::Cancelled => {}
            SlideshowToolbarRelease::Step(delta) => {
                self.preview_slideshow_step(delta);
            }
            SlideshowToolbarRelease::Exit => self.exit_preview(),
        }
        self.mark_dirty();
        true
    }

    /// Jump to the first (`last = false`) or last board — Home / End.
    pub fn preview_slideshow_to_end(&mut self, last: bool) -> bool {
        if !slideshow_flow::slideshow_to_end(&mut self.editor_state, self.preview.is_some(), last) {
            return false;
        }
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn slideshow_board_press(&mut self, x: f32, y: f32) {
        self.slideshow_press_screen = Some((x, y));
        self.slideshow_cursor = Some((x, y));
    }

    pub fn preview_slideshow_release_point(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        let (handled, dirty) = slideshow_flow::release_point(
            &mut self.editor_state,
            canvas,
            Point2D::new(x, y),
            self.slideshow_press_screen,
            &mut self.slideshow_cursor,
        );
        if dirty {
            self.mark_dirty();
        }
        handled
    }

    pub(in crate::widget_host) fn slideshow_board_release(&mut self) -> bool {
        match slideshow_flow::board_release(
            &mut self.slideshow_press_screen,
            self.slideshow_cursor,
            NODE_DRAG_THRESHOLD_PX,
        ) {
            SlideshowBoardRelease::Idle => false,
            SlideshowBoardRelease::Inert => {
                self.mark_dirty();
                true
            }
            SlideshowBoardRelease::Step(delta) => {
                self.preview_slideshow_step(delta);
                self.mark_dirty();
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_maps_through_pan_and_zoom_like_the_canvas_painter() {
        let canvas = Rect {
            origin: Point2D::new(100.0, 40.0),
            size: Point2D::new(1000.0, 700.0),
        };
        let mut viewport = op_editor_core::Viewport::IDENTITY;
        viewport.zoom = 0.5;
        viewport.pan_x = 20.0;
        viewport.pan_y = 10.0;
        let board = Rect {
            origin: Point2D::new(200.0, 400.0),
            size: Point2D::new(1920.0, 1080.0),
        };

        let screen = board_screen_rect(canvas, &viewport, board);

        assert_eq!(screen.origin.x, 100.0 + 20.0 + 100.0);
        assert_eq!(screen.origin.y, 40.0 + 10.0 + 200.0);
        assert_eq!(screen.size.x, 960.0);
        assert_eq!(screen.size.y, 540.0);
    }

    #[test]
    fn release_points_only_update_an_armed_board_gesture() {
        let mut host = WidgetHostNative::new();

        assert!(!host.preview_slideshow_release_point(90.0, 40.0, 390.0, 844.0));
        assert_eq!(host.slideshow_cursor, None);

        host.slideshow_board_press(20.0, 30.0);
        assert!(host.preview_slideshow_release_point(90.0, 40.0, 390.0, 844.0));
        assert_eq!(host.slideshow_cursor, Some((90.0, 40.0)));
    }
}

#[cfg(all(test, not(target_os = "windows")))]
#[path = "preview_slideshow_swipe_tests.rs"]
mod swipe_tests;

#[cfg(all(test, not(target_os = "windows")))]
#[path = "preview_slideshow_touch_tests.rs"]
mod touch_tests;
