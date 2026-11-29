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

use super::*;
use op_editor_ui::widgets::host_surface_bridge::SlideshowHostExt;
#[cfg(test)]
use op_editor_ui::widgets::preview_slideshow_flow::board_screen_rect;
#[cfg(test)]
use op_editor_ui::Point2D;

impl WidgetHostNative {
    /// Whether preview is currently presenting a deck.
    pub fn preview_slideshow_active(&self) -> bool {
        self.host_preview_slideshow_active()
    }

    /// Move the presentation one board forward (`1`) or back (`-1`).
    pub fn preview_slideshow_step(&mut self, delta: i32) -> bool {
        self.host_preview_slideshow_step(delta)
    }

    /// Paint the board on screen, letterboxed, plus the slide counter.
    pub(crate) fn paint_slideshow(
        &self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        rect: Rect,
    ) {
        self.host_paint_slideshow(backend, rect);
    }

    pub(crate) fn slideshow_toolbar_hover(&mut self, x: f32, y: f32, vw: f32, vh: f32) {
        self.host_slideshow_toolbar_hover(x, y, vw, vh);
    }

    /// Jump to the first (`last = false`) or last board — Home / End.
    pub fn preview_slideshow_to_end(&mut self, last: bool) -> bool {
        self.host_preview_slideshow_to_end(last)
    }

    pub fn preview_slideshow_release_point(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.host_preview_slideshow_release_point(x, y, vw, vh)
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
