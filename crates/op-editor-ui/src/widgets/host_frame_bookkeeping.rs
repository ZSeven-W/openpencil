//! Per-frame bookkeeping both host spines do around paint: rotating the
//! panel caches' owner tokens, constructing canvas layout transitions,
//! and folding the animation wake-up deadlines.
//!
//! All three were byte-identical in `op-host-native/src/widget_host.rs`
//! and `op-host-web/src/widget_host.rs`. They are pure over
//! `EditorState` + the widget-layer scene / transition types, so they
//! live here and each host keeps only the fields and the platform
//! clauses that genuinely differ (the native host adds gesture-degrade,
//! pan-cache-restore, live-preview and git-clone wake-ups; the web host
//! has no deadline pump of its own).

use std::collections::HashMap;

use op_editor_core::{EditorState, NodeId};

use crate::layout_scene::LayoutScene;
use crate::widgets::{AIChatPlaceholder, CanvasLayoutTransition};
use crate::Rect;

/// Rotate `chat_panel_owner` when the active chat session (tab) changed
/// since `last_chat_session_index` was recorded.
///
/// A fresh owner means the new tab's display-frame cursor hint reads
/// `None` (the thread-local slot still belongs to the old owner) until
/// this tab's next paint re-resolves and re-stamps it — the documented
/// one-frame isolation. Hosts call this at the top of the paint / probe
/// entry points so the very next resolve stores under the rotated owner.
pub fn rotate_chat_owner_if_session_changed(
    state: &EditorState,
    chat_panel_owner: &mut u64,
    last_chat_session_index: &mut usize,
) {
    let active = state.chat.active_index();
    if active != *last_chat_session_index {
        *last_chat_session_index = active;
        *chat_panel_owner = AIChatPlaceholder::next_owner();
    }
}

/// Rotate `chat_panel_owner` NOW, unconditionally — even when
/// `chat.active_index()` is unchanged.
///
/// Hosts call this synchronously at each session-mutation site (tab
/// switch / new tab / close tab). A tab switch changes the active
/// session but a pointer move can arrive before the next paint and run
/// the event-time cursor-shape hint, which would otherwise pair the
/// previous session's cached geometry with the new session's live
/// messages. Rotating unconditionally also covers same-index session
/// replacement — closing active tab 0 installs the next session at index
/// 0, closing the sole tab replaces it in place — which the index-only
/// poll in [`rotate_chat_owner_if_session_changed`] misses.
pub fn force_rotate_chat_owner(
    state: &EditorState,
    chat_panel_owner: &mut u64,
    last_chat_session_index: &mut usize,
) {
    *chat_panel_owner = AIChatPlaceholder::next_owner();
    *last_chat_session_index = state.chat.active_index();
}

/// Transition interpolating every node from `before` to `after`.
pub fn transition_between(
    before: &LayoutScene,
    after: &LayoutScene,
    now_ms: u64,
) -> Option<CanvasLayoutTransition> {
    CanvasLayoutTransition::between(before, after, now_ms)
}

/// [`transition_between`] with one node held out — the node the user is
/// actively dragging must not be animated toward its own drop position.
pub fn transition_between_excluding(
    before: &LayoutScene,
    after: &LayoutScene,
    now_ms: u64,
    excluded_id: &NodeId,
) -> Option<CanvasLayoutTransition> {
    CanvasLayoutTransition::between_excluding(before, after, now_ms, Some(excluded_id.as_str()))
}

/// Transition that animates exactly one node out of `bounds` — used
/// where the pre-mutation scene is unavailable but the moved node's
/// starting rect is known.
pub fn transition_from_single_bounds(
    node_id: &NodeId,
    bounds: Rect,
    now_ms: u64,
) -> Option<CanvasLayoutTransition> {
    let mut starts = HashMap::new();
    starts.insert(node_id.as_str().to_string(), bounds);
    CanvasLayoutTransition::from_start_bounds(starts, now_ms)
}

/// Fold `deadline` into `current`, keeping whichever wake-up comes
/// first. The scheduler wants the EARLIEST pending deadline, so every
/// contributing clause reduces through this.
pub fn earliest(current: Option<u64>, deadline: u64) -> Option<u64> {
    Some(current.map_or(deadline, |current| current.min(deadline)))
}

/// Fold a preview session deadline into the host's shared deadline chain.
///
/// Preview deadlines are absolute host-clock milliseconds. A stale deadline
/// can otherwise re-arm a native timer or browser pump at the current instant
/// forever, so a reported deadline is always kept at least one millisecond in
/// the future. `None` leaves the existing host clauses unchanged.
pub fn fold_preview_deadline(
    current: Option<u64>,
    preview_deadline: Option<u64>,
    now_ms: u64,
) -> Option<u64> {
    let Some(deadline) = preview_deadline else {
        return current;
    };
    earliest(current, deadline.max(now_ms.saturating_add(1)))
}

/// The platform-independent part of the next animation wake-up: agent
/// reveal + generation-scan indicators, the canvas layout transition,
/// the focused text input's caret blink, and the two hover dwells (the
/// top-bar tooltip's and the chat's pinned-style card's). `None` =
/// nothing animating from these sources.
///
/// Hosts fold their own platform clauses on top through [`earliest`].
pub fn base_animation_deadline_ms(
    state: &EditorState,
    transition: Option<&CanvasLayoutTransition>,
    now_ms: u64,
) -> Option<u64> {
    let mut next = op_editor_core::agent_indicators::next_reveal_deadline_ms(now_ms);
    if let Some(deadline) =
        op_editor_core::agent_indicators::next_generation_scan_deadline_ms(now_ms)
    {
        next = earliest(next, deadline);
    }
    if let Some(deadline) = transition.and_then(|t| t.next_deadline_ms(now_ms)) {
        next = earliest(next, deadline);
    }
    if let Some(input) = state.active_text_input() {
        next = earliest(next, input.next_blink_flip_ms(now_ms));
    }
    // A dwelling top-bar tooltip becomes due without any further input,
    // so its instant has to reach the scheduler or the tooltip would
    // only ever appear on the user's next mouse jiggle.
    if let Some(deadline) =
        crate::widgets::top_bar_tooltip::next_deadline_ms(&state.editor_ui, now_ms)
    {
        next = earliest(next, deadline);
    }
    if let Some(deadline) =
        crate::widgets::canvas_prototype_connections::tooltip::deadline(&state.editor_ui)
            .filter(|due| *due > now_ms)
    {
        next = earliest(next, deadline);
    }
    if let Some(deadline) =
        crate::widgets::control_tooltip::next_deadline_ms(&state.editor_ui, now_ms)
    {
        next = earliest(next, deadline);
    }
    // A toast expires at a wall instant with no input event behind it, so its
    // expiry has to reach the scheduler or the banner would sit there until
    // the user's next mouse move. Folded in here rather than in either host,
    // which is what keeps native and web identical.
    if let Some(deadline) =
        crate::widgets::editor_toast_flow::next_deadline_ms(&state.editor_ui, now_ms)
    {
        next = earliest(next, deadline);
    }
    // Same reason for the chat's pinned-style card: its dwell expires without
    // any further input, and a card that only appeared on the next mouse
    // jiggle would read as the hover not working.
    if let Some(deadline) =
        crate::widgets::ai_chat_style_card::next_deadline_ms(&state.editor_ui, now_ms)
    {
        next = earliest(next, deadline);
    }
    // Same reason for the workspace entrance motion (fade + rise): it
    // settles without any input event behind it, so the scheduler must
    // keep frames coming until the window has played out.
    if let Some(deadline) = state.editor_ui.workspace.entrance_deadline_ms(now_ms) {
        next = earliest(next, deadline);
    }
    // A playing motion timeline moves its playhead every frame.
    if let Some(deadline) = state.motion_timeline_deadline(now_ms) {
        next = earliest(next, deadline);
    }
    // An animated shader fill (a `time` uniform) changes every frame with
    // no input behind it; keep frames coming while one is on screen.
    if crate::shader_clock::animated_shader_on_screen() {
        next = earliest(
            next,
            now_ms.saturating_add(crate::shader_clock::ANIMATED_SHADER_FRAME_MS),
        );
    }
    // The narrow-window chat drawer's slide, likewise.
    if let Some(deadline) = state.editor_ui.workspace_drawer_deadline_ms(now_ms) {
        next = earliest(next, deadline);
    }
    // Same reason for the Home entrance choreography: the staggered rise
    // and the underline draw run on their own clock, so the scheduler
    // must keep frames coming until the whole window has played out.
    if let Some(deadline) = state.editor_ui.home.entrance_deadline_ms(now_ms) {
        next = earliest(next, deadline);
    }
    // The explore-card hover lift (300 ms in and out) and the example
    // art crossfade run on the same clock.
    if let Some(deadline) = state.editor_ui.home.hover_lift_deadline_ms(now_ms) {
        next = earliest(next, deadline);
    }
    if let Some(deadline) = state.editor_ui.home.art_deadline_ms(now_ms) {
        next = earliest(next, deadline);
    }
    next
}

/// Shared canvas node-drag gesture state used by both `op-host-native` and
/// `op-host-web`.
#[derive(Debug, Clone, Copy)]
pub struct HostNodeDragState {
    pub last_screen_x: f32,
    pub last_screen_y: f32,
    pub press_screen_x: f32,
    pub press_screen_y: f32,
    pub moved: bool,
    pub total_dx: f64,
    pub total_dy: f64,
    pub overlay_bounds: Option<Rect>,
}

impl HostNodeDragState {
    /// Construct a fresh drag gesture anchored at screen coordinate `(x, y)`.
    pub fn at(x: f32, y: f32) -> Self {
        Self {
            last_screen_x: x,
            last_screen_y: y,
            press_screen_x: x,
            press_screen_y: y,
            moved: false,
            total_dx: 0.0,
            total_dy: 0.0,
            overlay_bounds: None,
        }
    }

    /// Construct a minimal commit stub carrying only drop-release displacement.
    pub fn commit_stub(moved: bool, total_dx: f64, total_dy: f64) -> Self {
        Self {
            last_screen_x: 0.0,
            last_screen_y: 0.0,
            press_screen_x: 0.0,
            press_screen_y: 0.0,
            moved,
            total_dx,
            total_dy,
            overlay_bounds: None,
        }
    }
}

/// Outcome of stepping a canvas node-drag slot through the shared threshold/activation path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NodeDragSlotStep {
    BelowThreshold,
    Cancelled,
    Ready { zoom: f32 },
}

/// Compact parameter pack for selection-handle resize moves.
#[derive(Debug, Clone, Copy)]
pub struct HandleResizeParams {
    pub handle: crate::widgets::SelectionHandle,
    pub start_screen_x: f32,
    pub start_screen_y: f32,
    pub start_bounds: Rect,
    pub start_authored_x: Option<f64>,
    pub start_authored_y: Option<f64>,
}

/// Compact parameter pack for [`device_frame_content_clip_params`].
#[derive(Debug, Clone, Copy)]
pub struct DeviceFrameClipParams {
    pub frame: Rect,
    pub content_origin: crate::Point2D,
    pub fit: f32,
    pub scroll_y: f32,
    pub top_strip_h: f32,
    pub bottom_strip_h: f32,
}

/// Compute `(content_clip, content_origin)` for a device-framed preview from a
/// single parameter pack.
pub fn device_frame_content_clip_params(params: DeviceFrameClipParams) -> (Rect, crate::Point2D) {
    crate::widgets::host_input_flow::device_frame_content_clip_and_origin(
        params.frame,
        params.content_origin,
        params.fit,
        params.scroll_y,
        params.top_strip_h,
        params.bottom_strip_h,
    )
}

/// Probe result for workspace live-generation pump ticks.
#[derive(Debug, Clone, Copy)]
pub struct WorkspacePumpProbe {
    pub count: usize,
    pub selected: usize,
    pub bounds: Option<(f32, f32, f32, f32)>,
    pub refit_due: bool,
}

/// Zero-sized origin rect helper shared by preview device-frame initialization.
pub const fn zero_rect() -> Rect {
    Rect {
        origin: crate::Point2D { x: 0.0, y: 0.0 },
        size: crate::Point2D { x: 0.0, y: 0.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::fold_preview_deadline;

    #[test]
    fn preview_deadline_is_folded_and_clamped_only_when_present() {
        assert_eq!(fold_preview_deadline(None, None, 100), None);
        assert_eq!(fold_preview_deadline(Some(150), None, 100), Some(150));
        assert_eq!(fold_preview_deadline(None, Some(116), 100), Some(116));
        assert_eq!(fold_preview_deadline(None, Some(100), 100), Some(101));
        assert_eq!(fold_preview_deadline(Some(300), Some(200), 100), Some(200));
    }
}
