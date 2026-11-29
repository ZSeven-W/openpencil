//! Pure W3C `PointerEvent` multi-touch, stylus, and gesture state machine.
//!
//! No DOM access and no `Instant::now()` calls (which panic on
//! `wasm32-unknown-unknown`): callers pass logical viewport coordinates and
//! monotonic millisecond timestamps (`t_ms`), keeping every gesture branch
//! unit-testable natively and identical in browsers.
//!
//! Covers:
//! - Unified mouse / touch / pen pointer tracking (`pointerdown`/`move`/`up`)
//! - Pen-active palm rejection (with short post-lift grace period)
//! - Single-finger tap, drag, and 450 ms long-press (<= 8 px slop) -> context menu
//! - Two-finger pinch-to-zoom + midpoint pan -> `PinchPan`
//! - Dynamic `Density::Touch` (`editor_ui.touch`) transitions on pointer-kind change
//! - Drag cleanup on `pointercancel`, `lostpointercapture`, `visibilitychange`, and `blur`

use super::pointer::{classify_mouse_press_button, MousePressAction};

/// Duration a stationary single touch must be held to open a context menu.
pub const LONG_PRESS_DURATION_MS: u64 = 450;
/// Maximum pointer travel (logical px) allowed while arming a long-press.
pub const LONG_PRESS_SLOP_PX: f32 = 8.0;
/// Grace window (ms) after a stylus lifts during which palm touches stay ignored.
pub const PEN_PALM_REJECTION_GRACE_MS: u64 = 180;
/// Scales log-ratio pinch distance deltas into canvas zoom wheel units.
pub const PINCH_ZOOM_GAIN: f32 = 420.0;
/// Hard per-event clamp matching `event::pointer::MAX_CANVAS_ZOOM_DELTA`.
const MAX_PINCH_ZOOM_DELTA: f32 = 175.0;

/// CSS lock applied to the interactive editor `<canvas>` so browser pan/zoom,
/// callouts, text selection, and overscroll bounce do not hijack gestures.
pub const CANVAS_TOUCH_LOCK_CSS: &str = "touch-action: none; user-select: none; \
-webkit-user-select: none; -webkit-touch-callout: none; overscroll-behavior: none;";

/// Normalized W3C `PointerEvent.pointerType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Mouse,
    Touch,
    Pen,
}

impl PointerKind {
    /// Parse a W3C `PointerEvent.pointerType` string. Unknown/empty values
    /// default to `Mouse` per the W3C Pointer Events specification.
    pub fn from_w3c(raw: &str) -> Self {
        match raw {
            "touch" => Self::Touch,
            "pen" => Self::Pen,
            _ => Self::Mouse,
        }
    }

    /// Whether this pointer kind should activate touch density (`editor_ui.touch`).
    pub fn prefers_touch_density(self) -> bool {
        matches!(self, Self::Touch)
    }
}

/// Pure input sample extracted from one W3C `PointerEvent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerSample {
    pub pointer_id: i32,
    pub kind: PointerKind,
    pub x: f32,
    pub y: f32,
    pub button: i16,
    pub pressure: f32,
    pub tilt_x: i32,
    pub tilt_y: i32,
    pub is_primary: bool,
    pub t_ms: u64,
}

impl PointerSample {
    /// Convenience constructor for mouse/touch samples without stylus tilt.
    pub fn simple(
        pointer_id: i32,
        kind: PointerKind,
        x: f32,
        y: f32,
        button: i16,
        t_ms: u64,
    ) -> Self {
        Self {
            pointer_id,
            kind,
            x,
            y,
            button,
            pressure: if matches!(kind, PointerKind::Mouse) {
                0.5
            } else {
                1.0
            },
            tilt_x: 0,
            tilt_y: 0,
            is_primary: true,
            t_ms,
        }
    }
}

/// Host-level editor actions emitted by [`PointerGestureTracker`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchAction {
    /// Switch `editor_ui.touch` density on/off when the input modality changes.
    SetTouchDensity(bool),
    /// Primary button or single-finger touch press.
    PrimaryPress { x: f32, y: f32 },
    /// Middle mouse button pan start.
    MiddlePanStart { x: f32, y: f32 },
    /// Right mouse button or 450 ms stationary single-finger long-press.
    ContextPress { x: f32, y: f32 },
    /// Pointer hover or active single-pointer drag move.
    CursorMove { x: f32, y: f32 },
    /// End of an active press/drag (or cancellation cleanup).
    Release { was_middle_pan: bool },
    /// Simultaneous two-finger pinch zoom and midpoint pan.
    PinchPan {
        midpoint_x: f32,
        midpoint_y: f32,
        pan_dx: f32,
        pan_dy: f32,
        zoom_delta_y: f32,
    },
}

#[derive(Debug, Clone, Copy)]
struct ActiveTouch {
    pointer_id: i32,
    x: f32,
    y: f32,
    down_x: f32,
    down_y: f32,
    down_ms: u64,
}

#[derive(Debug, Clone, Copy)]
struct PinchSnapshot {
    midpoint_x: f32,
    midpoint_y: f32,
    distance: f32,
}

#[derive(Debug, Clone, Copy)]
struct ActiveNonTouch {
    pointer_id: i32,
    kind: PointerKind,
    was_middle_pan: bool,
}

/// Stateful multi-touch, mouse, and stylus gesture recognizer for the web canvas.
#[derive(Debug, Default)]
pub struct PointerGestureTracker {
    touches: Vec<ActiveTouch>,
    non_touch: Option<ActiveNonTouch>,
    single_touch_drag_active: bool,
    pinch_active: bool,
    pinch_snapshot: Option<PinchSnapshot>,
    long_press_armed: bool,
    long_press_fired: bool,
    pen_in_contact: bool,
    last_pen_activity_ms: Option<u64>,
    last_touch_density: Option<bool>,
}

impl PointerGestureTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a single-finger long-press is currently armed and waiting for
    /// [`LONG_PRESS_DURATION_MS`] to elapse.
    pub fn is_long_press_armed(&self) -> bool {
        self.long_press_armed && !self.long_press_fired && self.touches.len() == 1
    }

    /// Whether a pen is currently down or within the palm-rejection grace window.
    pub fn is_palm_rejection_active(&self, now_ms: u64) -> bool {
        self.pen_in_contact
            || self
                .last_pen_activity_ms
                .is_some_and(|t| now_ms.saturating_sub(t) <= PEN_PALM_REJECTION_GRACE_MS)
    }

    /// Number of currently tracked active touch contacts.
    pub fn active_touch_count(&self) -> usize {
        self.touches.len()
    }

    /// Handle a W3C `pointerdown` event.
    pub fn on_pointer_down(&mut self, sample: PointerSample) -> Vec<TouchAction> {
        let mut actions = Vec::new();
        match sample.kind {
            PointerKind::Touch => {
                if self.is_palm_rejection_active(sample.t_ms) {
                    return actions;
                }
                self.maybe_emit_touch_density(true, &mut actions);
                // Replace if browser re-delivered the same pointer_id.
                self.touches.retain(|t| t.pointer_id != sample.pointer_id);
                self.touches.push(ActiveTouch {
                    pointer_id: sample.pointer_id,
                    x: sample.x,
                    y: sample.y,
                    down_x: sample.x,
                    down_y: sample.y,
                    down_ms: sample.t_ms,
                });

                if self.touches.len() == 1 {
                    self.pinch_active = false;
                    self.pinch_snapshot = None;
                    self.long_press_armed = true;
                    self.long_press_fired = false;
                    self.single_touch_drag_active = true;
                    actions.push(TouchAction::PrimaryPress {
                        x: sample.x,
                        y: sample.y,
                    });
                } else if self.touches.len() == 2 {
                    // Transition from single-finger drag into two-finger pinch+pan.
                    self.long_press_armed = false;
                    if self.single_touch_drag_active {
                        self.single_touch_drag_active = false;
                        actions.push(TouchAction::Release {
                            was_middle_pan: false,
                        });
                    }
                    self.pinch_active = true;
                    self.pinch_snapshot = Some(Self::compute_pinch(&self.touches));
                } else {
                    self.long_press_armed = false;
                }
            }
            PointerKind::Pen | PointerKind::Mouse => {
                if matches!(sample.kind, PointerKind::Pen) {
                    self.pen_in_contact = true;
                    self.last_pen_activity_ms = Some(sample.t_ms);
                    // Cancel any accidental palm touch that landed just before the stylus.
                    self.cancel_all_touches(&mut actions);
                }
                self.maybe_emit_touch_density(false, &mut actions);
                let button_action = classify_mouse_press_button(sample.button);
                match button_action {
                    MousePressAction::PrimaryPress => {
                        self.non_touch = Some(ActiveNonTouch {
                            pointer_id: sample.pointer_id,
                            kind: sample.kind,
                            was_middle_pan: false,
                        });
                        actions.push(TouchAction::PrimaryPress {
                            x: sample.x,
                            y: sample.y,
                        });
                    }
                    MousePressAction::MiddlePan => {
                        self.non_touch = Some(ActiveNonTouch {
                            pointer_id: sample.pointer_id,
                            kind: sample.kind,
                            was_middle_pan: true,
                        });
                        actions.push(TouchAction::MiddlePanStart {
                            x: sample.x,
                            y: sample.y,
                        });
                    }
                    MousePressAction::ContextPress => {
                        actions.push(TouchAction::ContextPress {
                            x: sample.x,
                            y: sample.y,
                        });
                    }
                    MousePressAction::Ignore => {}
                }
            }
        }
        actions
    }

    /// Handle a W3C `pointermove` event.
    pub fn on_pointer_move(&mut self, sample: PointerSample) -> Vec<TouchAction> {
        let mut actions = Vec::new();
        match sample.kind {
            PointerKind::Touch => {
                if self.is_palm_rejection_active(sample.t_ms) {
                    return actions;
                }
                let Some(slot) = self
                    .touches
                    .iter_mut()
                    .find(|t| t.pointer_id == sample.pointer_id)
                else {
                    return actions;
                };
                slot.x = sample.x;
                slot.y = sample.y;

                if self.touches.len() >= 2 && self.pinch_active {
                    let next = Self::compute_pinch(&self.touches);
                    if let Some(prev) = self.pinch_snapshot {
                        let pan_dx = next.midpoint_x - prev.midpoint_x;
                        let pan_dy = next.midpoint_y - prev.midpoint_y;
                        let zoom_delta_y = if prev.distance > 1.0 && next.distance > 1.0 {
                            ((next.distance / prev.distance).ln() * PINCH_ZOOM_GAIN)
                                .clamp(-MAX_PINCH_ZOOM_DELTA, MAX_PINCH_ZOOM_DELTA)
                        } else {
                            0.0
                        };
                        if pan_dx.abs() > f32::EPSILON
                            || pan_dy.abs() > f32::EPSILON
                            || zoom_delta_y.abs() > f32::EPSILON
                        {
                            actions.push(TouchAction::PinchPan {
                                midpoint_x: next.midpoint_x,
                                midpoint_y: next.midpoint_y,
                                pan_dx,
                                pan_dy,
                                zoom_delta_y,
                            });
                        }
                    }
                    self.pinch_snapshot = Some(next);
                } else if self.touches.len() == 1 && !self.pinch_active && !self.long_press_fired {
                    let touch = self.touches[0];
                    let travel = (touch.x - touch.down_x).hypot(touch.y - touch.down_y);
                    if travel > LONG_PRESS_SLOP_PX {
                        self.long_press_armed = false;
                    }
                    actions.push(TouchAction::CursorMove {
                        x: sample.x,
                        y: sample.y,
                    });
                }
            }
            PointerKind::Pen => {
                // Stylus hover above the digitizer also activates palm rejection.
                self.last_pen_activity_ms = Some(sample.t_ms);
                self.maybe_emit_touch_density(false, &mut actions);
                actions.push(TouchAction::CursorMove {
                    x: sample.x,
                    y: sample.y,
                });
            }
            PointerKind::Mouse => {
                actions.push(TouchAction::CursorMove {
                    x: sample.x,
                    y: sample.y,
                });
            }
        }
        actions
    }

    /// Poll whether an armed single-finger touch has reached the 450 ms
    /// long-press threshold without exceeding the 8 px movement slop.
    pub fn poll_long_press(&mut self, now_ms: u64) -> Vec<TouchAction> {
        let mut actions = Vec::new();
        if !self.is_long_press_armed() || self.pinch_active {
            return actions;
        }
        let touch = self.touches[0];
        let travel = (touch.x - touch.down_x).hypot(touch.y - touch.down_y);
        if travel > LONG_PRESS_SLOP_PX {
            self.long_press_armed = false;
            return actions;
        }
        if now_ms.saturating_sub(touch.down_ms) >= LONG_PRESS_DURATION_MS {
            self.long_press_armed = false;
            self.long_press_fired = true;
            if self.single_touch_drag_active {
                self.single_touch_drag_active = false;
                actions.push(TouchAction::Release {
                    was_middle_pan: false,
                });
            }
            actions.push(TouchAction::ContextPress {
                x: touch.x,
                y: touch.y,
            });
        }
        actions
    }

    /// Handle a W3C `pointerup` event.
    pub fn on_pointer_up(&mut self, sample: PointerSample) -> Vec<TouchAction> {
        let mut actions = Vec::new();
        match sample.kind {
            PointerKind::Touch => {
                let existed = self
                    .touches
                    .iter()
                    .any(|t| t.pointer_id == sample.pointer_id);
                if !existed {
                    return actions;
                }
                self.touches.retain(|t| t.pointer_id != sample.pointer_id);
                self.long_press_armed = false;
                if self.touches.is_empty() {
                    if self.single_touch_drag_active {
                        self.single_touch_drag_active = false;
                        actions.push(TouchAction::Release {
                            was_middle_pan: false,
                        });
                    }
                    self.pinch_active = false;
                    self.pinch_snapshot = None;
                    self.long_press_fired = false;
                } else if self.touches.len() < 2 {
                    // Stay in pinch-cooldown until all fingers lift so the
                    // remaining finger does not jump into a canvas drag.
                    self.pinch_snapshot = None;
                }
            }
            PointerKind::Pen | PointerKind::Mouse => {
                if matches!(sample.kind, PointerKind::Pen) {
                    self.pen_in_contact = false;
                    self.last_pen_activity_ms = Some(sample.t_ms);
                }
                if let Some(active) = self.non_touch {
                    if active.pointer_id == sample.pointer_id {
                        self.non_touch = None;
                        actions.push(TouchAction::Release {
                            was_middle_pan: active.was_middle_pan,
                        });
                    }
                } else if sample.button == 0 || sample.button == 1 {
                    // Window-level release fallback when pointerdown predated tracking.
                    actions.push(TouchAction::Release {
                        was_middle_pan: sample.button == 1,
                    });
                }
            }
        }
        actions
    }

    /// Handle `pointercancel` or `lostpointercapture` for one pointer id.
    pub fn on_pointer_cancel(&mut self, pointer_id: i32, t_ms: u64) -> Vec<TouchAction> {
        let mut actions = Vec::new();
        if let Some(active) = self.non_touch {
            if active.pointer_id == pointer_id {
                if matches!(active.kind, PointerKind::Pen) {
                    self.pen_in_contact = false;
                    self.last_pen_activity_ms = Some(t_ms);
                }
                self.non_touch = None;
                actions.push(TouchAction::Release {
                    was_middle_pan: active.was_middle_pan,
                });
            }
        }
        let had_touch = self.touches.iter().any(|t| t.pointer_id == pointer_id);
        if had_touch {
            self.touches.retain(|t| t.pointer_id != pointer_id);
            self.long_press_armed = false;
            if self.touches.is_empty() {
                if self.single_touch_drag_active {
                    self.single_touch_drag_active = false;
                    actions.push(TouchAction::Release {
                        was_middle_pan: false,
                    });
                }
                self.pinch_active = false;
                self.pinch_snapshot = None;
                self.long_press_fired = false;
            } else if self.touches.len() < 2 {
                self.pinch_snapshot = None;
            }
        }
        actions
    }

    /// Abort all active gestures — called on `visibilitychange` (hidden) and
    /// window `blur` so backgrounding a tab never strands a drag.
    pub fn reset_all(&mut self) -> Vec<TouchAction> {
        let mut actions = Vec::new();
        if let Some(active) = self.non_touch.take() {
            actions.push(TouchAction::Release {
                was_middle_pan: active.was_middle_pan,
            });
        }
        self.pen_in_contact = false;
        self.cancel_all_touches(&mut actions);
        actions
    }

    fn cancel_all_touches(&mut self, actions: &mut Vec<TouchAction>) {
        self.touches.clear();
        self.long_press_armed = false;
        self.long_press_fired = false;
        self.pinch_active = false;
        self.pinch_snapshot = None;
        if self.single_touch_drag_active {
            self.single_touch_drag_active = false;
            actions.push(TouchAction::Release {
                was_middle_pan: false,
            });
        }
    }

    fn maybe_emit_touch_density(&mut self, touch: bool, actions: &mut Vec<TouchAction>) {
        if self.last_touch_density != Some(touch) {
            self.last_touch_density = Some(touch);
            actions.push(TouchAction::SetTouchDensity(touch));
        }
    }

    fn compute_pinch(touches: &[ActiveTouch]) -> PinchSnapshot {
        let (a, b) = (touches[0], touches[1]);
        PinchSnapshot {
            midpoint_x: (a.x + b.x) * 0.5,
            midpoint_y: (a.y + b.y) * 0.5,
            distance: (b.x - a.x).hypot(b.y - a.y),
        }
    }
}

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;
