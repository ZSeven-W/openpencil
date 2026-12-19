//! Shared deck-slideshow presentation flow for native and web hosts.
//!
//! Single-sources board screen-rect projection, camera fitting, toolbar
//! hit-testing / hover / release state transitions, and tap/swipe gesture
//! discrimination so `op-host-native` and `op-host-web` stay in lock-step.

use op_editor_core::preview_slideshow::SlideshowToolbarButton;
use op_editor_core::{EditorState, PreviewDeviceKind, Viewport};

use crate::widgets::{PaintCx, SlideshowToolbar};
use crate::{Point2D, Rect, RenderBackend, Theme};

/// Minimum screen-space travel before a presentation drag becomes a swipe.
pub const SLIDESHOW_SWIPE_THRESHOLD_PX: f32 = 48.0;

/// Horizontal motion must beat vertical motion by this factor before a deck
/// changes slides.
pub const SLIDESHOW_SWIPE_AXIS_DOMINANCE: f32 = 1.25;

/// Outcome of releasing a slideshow toolbar press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideshowToolbarRelease {
    /// Press was dragged off the button and cancelled.
    Cancelled,
    /// Step forward (`1`) or backward (`-1`).
    Step(i32),
    /// Exit presentation mode.
    Exit,
}

/// Outcome of releasing a slideshow board press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideshowBoardRelease {
    /// No board press was in flight.
    Idle,
    /// Press finished without changing slides (inert drag).
    Inert,
    /// Tap or horizontal swipe requesting a slide step (`1` or `-1`).
    Step(i32),
}

/// Project a scene-space board rect through the canvas pan/zoom into screen
/// space, matching the canvas painter's `canvas_origin + pan + doc * zoom`.
pub fn board_screen_rect(canvas: Rect, viewport: &Viewport, board: Rect) -> Rect {
    Rect {
        origin: Point2D::new(
            canvas.origin.x + viewport.pan_x + board.origin.x * viewport.zoom,
            canvas.origin.y + viewport.pan_y + board.origin.y * viewport.zoom,
        ),
        size: Point2D::new(board.size.x * viewport.zoom, board.size.y * viewport.zoom),
    }
}

/// Start a deck slideshow in `state` if the active document is a deck,
/// switching preview device mode to [`PreviewDeviceKind::Canvas`].
pub fn begin_slideshow_state(state: &mut EditorState) -> bool {
    if state.preview_slideshow().is_none() {
        return false;
    }
    state.editor_ui.preview.device = Some(PreviewDeviceKind::Canvas);
    true
}

/// Fit `board` into `canvas_size` with zero padding (letterboxed presentation).
/// Returns whether the camera viewport changed.
pub fn frame_slideshow_board(
    state: &mut EditorState,
    board: Rect,
    canvas_size: (f32, f32),
) -> bool {
    let before = state.viewport;
    state
        .viewport
        .fit_to(board, canvas_size.0, canvas_size.1, 0.0);
    state.viewport != before
}

/// Step the active slideshow forward (`1`) or back (`-1`).
pub fn step_slideshow(state: &mut EditorState, has_session: bool, delta: i32) -> bool {
    has_session && state.preview_slideshow().is_some() && state.step_preview_slideshow(delta)
}

/// Jump the active slideshow to the first (`last = false`) or last board.
pub fn slideshow_to_end(state: &mut EditorState, has_session: bool, last: bool) -> bool {
    has_session && state.preview_slideshow().is_some() && state.preview_slideshow_to_end(last)
}

/// Paint the clipped slideshow scene (via caller-supplied `paint_scene`) and
/// the floating [`SlideshowToolbar`] above it.
pub fn paint_slideshow(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    theme: &Theme,
    canvas_rect: Rect,
    board_scene_rect: Option<Rect>,
    paint_scene: impl FnOnce(&mut dyn RenderBackend),
) {
    let Some(slideshow) = state.preview_slideshow() else {
        return;
    };
    if let Some(board) = board_scene_rect {
        let screen = board_screen_rect(canvas_rect, &state.viewport, board);
        backend.save();
        backend.clip_rect(screen);
        paint_scene(backend);
        backend.restore();
    }
    let label = slideshow.counter_label();
    let toolbar = SlideshowToolbar {
        label: &label,
        can_go_back: slideshow.can_go_back(),
        can_go_forward: slideshow.can_go_forward(),
        hover: state.editor_ui.preview.toolbar_hover,
        pressed: state.editor_ui.preview.toolbar_pressed,
    };
    let mut cx = PaintCx { backend };
    toolbar.paint(&mut cx, canvas_rect, theme);
}

/// Handle a pointer press against the slideshow toolbar.
pub fn toolbar_press(
    state: &mut EditorState,
    canvas: Rect,
    point: Point2D,
    cursor: &mut Option<(f32, f32)>,
) -> bool {
    let Some(label) = state.preview_slideshow().map(|s| s.counter_label()) else {
        return false;
    };
    if !SlideshowToolbar::contains(canvas, &label, point) {
        return false;
    }
    let hit = SlideshowToolbar::hit_test(canvas, &label, point);
    state.editor_ui.preview.toolbar_pressed = hit;
    state.editor_ui.preview.toolbar_hover = hit;
    *cursor = Some((point.x, point.y));
    true
}

/// Update slideshow toolbar hover wash and tracked cursor position.
/// Returns whether hover state changed.
pub fn toolbar_hover(
    state: &mut EditorState,
    canvas: Rect,
    point: Point2D,
    cursor: &mut Option<(f32, f32)>,
) -> bool {
    *cursor = Some((point.x, point.y));
    let Some(label) = state.preview_slideshow().map(|s| s.counter_label()) else {
        return false;
    };
    let hit = SlideshowToolbar::hit_test(canvas, &label, point);
    if state.editor_ui.preview.toolbar_hover != hit {
        state.editor_ui.preview.toolbar_hover = hit;
        true
    } else {
        false
    }
}

/// Resolve a slideshow toolbar release. Returns `None` when no toolbar press
/// was in flight.
pub fn toolbar_release(state: &mut EditorState) -> Option<SlideshowToolbarRelease> {
    let pressed = state.editor_ui.preview.toolbar_pressed.take()?;
    if state.editor_ui.preview.toolbar_hover != Some(pressed) {
        return Some(SlideshowToolbarRelease::Cancelled);
    }
    Some(match pressed {
        SlideshowToolbarButton::Previous => SlideshowToolbarRelease::Step(-1),
        SlideshowToolbarButton::Next => SlideshowToolbarRelease::Step(1),
        SlideshowToolbarButton::Exit => SlideshowToolbarRelease::Exit,
    })
}

/// Record the authoritative pointer-up point for an armed slideshow gesture.
/// Returns `(handled, dirty)`.
pub fn release_point(
    state: &mut EditorState,
    canvas: Rect,
    point: Point2D,
    press_screen: Option<(f32, f32)>,
    cursor: &mut Option<(f32, f32)>,
) -> (bool, bool) {
    if state.editor_ui.preview.toolbar_pressed.is_some() {
        let dirty = toolbar_hover(state, canvas, point, cursor);
        return (true, dirty);
    }
    if press_screen.is_none() {
        return (false, false);
    }
    *cursor = Some((point.x, point.y));
    (true, false)
}

/// Discriminate a board tap vs horizontal swipe vs inert drag on release.
pub fn board_release(
    press_screen: &mut Option<(f32, f32)>,
    cursor: Option<(f32, f32)>,
    tap_threshold_px: f32,
) -> SlideshowBoardRelease {
    let Some((press_x, press_y)) = press_screen.take() else {
        return SlideshowBoardRelease::Idle;
    };
    let (last_x, last_y) = cursor.unwrap_or((press_x, press_y));
    let delta_x = last_x - press_x;
    let delta_y = last_y - press_y;
    let horizontal = delta_x.abs();
    let vertical = delta_y.abs();
    let travel = horizontal.max(vertical);
    if travel <= tap_threshold_px {
        SlideshowBoardRelease::Step(1)
    } else if horizontal >= SLIDESHOW_SWIPE_THRESHOLD_PX
        && horizontal >= vertical * SLIDESHOW_SWIPE_AXIS_DOMINANCE
    {
        SlideshowBoardRelease::Step(if delta_x < 0.0 { 1 } else { -1 })
    } else {
        SlideshowBoardRelease::Inert
    }
}
