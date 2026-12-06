//! Pan-cache state and interaction-degrade bookkeeping on `WidgetHostNative`.
//!
//! With the Wave 4 cutover to pure-Rust `wgpu` (`jian-render`'s GPU
//! `PanTileCache`), the legacy Skia offscreen `skia_safe::Surface` bitmap cache
//! is no longer required; this module preserves the host's pan-cache usability
//! predicates, stats counters, and progressive-restore hooks.

use super::WidgetHostNative;
use op_editor_ui::Rect;

pub(in crate::widget_host) struct CanvasPanCache;

pub(in crate::widget_host) struct PanCacheRestore {
    pub _tiles: Vec<Rect>,
}

impl WidgetHostNative {
    /// Whether the current frame would be eligible for pan caching.
    #[allow(dead_code)]
    pub(in crate::widget_host) fn pan_cache_usable(&self) -> bool {
        self.fast_interaction_active()
            && self.preview.is_none()
            && self
                .layout_transition
                .as_ref()
                .is_none_or(|transition| !transition.is_active(self.now_ms))
            && op_editor_core::agent_indicators::snapshot_at_if_active(self.now_ms).is_none()
            && self.node_drag.is_none()
            && self.marquee_drag.is_none()
            && self.editor_state.editor_ui.starter_ghost.is_none()
            && !op_editor_ui::shader_clock::animated_shader_on_screen()
            && !op_editor_ui::widgets::canvas_paint_scene::motion_timeline_playing(
                &self.editor_state,
            )
    }

    /// Clear any pan-cache bookkeeping state (called on document/scene mutation).
    pub(in crate::widget_host) fn drop_pan_cache(&mut self) {
        self.pan_cache = None;
        self.pan_cache_restore = None;
    }

    /// Observability: `(blit_frames, scroll_refreshes, layer_builds)` counters.
    pub fn pan_cache_stats(&self) -> (u64, u64, u64) {
        (
            self.pan_cache_blits,
            self.pan_cache_scrolls,
            self.pan_cache_builds,
        )
    }

    /// Observability: whether a pan/zoom gesture is hot. The canvas paints
    /// at full quality either way; the slow-frame log uses this to tag
    /// gesture frames.
    pub fn interaction_degrade_active(&self) -> bool {
        self.fast_interaction_active()
    }
}
