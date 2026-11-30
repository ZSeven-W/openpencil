//! Host-side bridge for the hidden accessibility DOM mirror (#57).
//!
//! Two responsibilities, both thin over the shared
//! `op_editor_ui::accessibility_regions` (which the native host's
//! `widget_host/a11y.rs` also drives):
//!
//! 1. **Enumerate** the editor's always-present regions at the rects the
//!    web paint pass (`widget_host/paint.rs`) places them, and let the
//!    shared layer assemble the `accesskit::TreeUpdate`. The CanvasKit
//!    mount renders that update into the hidden DOM mirror
//!    (`crate::a11y_dom`) so screen readers can read the opaque canvas.
//! 2. **Route** incoming DOM accessibility events (focus / click on a
//!    mirror node) back into editor state — focusing the chat input,
//!    blurring it when focus moves to the canvas / a panel, or activating
//!    a tool. These keep the painted frame in lock-step with the screen
//!    reader's focus.

use super::WidgetHost;
use op_editor_ui::accessibility_regions as a11y_regions;
use op_editor_ui::widgets::host_panel_bridge::A11yHostExt;

impl WidgetHost {
    /// Assemble the accessibility tree (including Layer-3 Canvas `SceneNode`s).
    pub fn accessibility_tree_update(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
    ) -> accesskit::TreeUpdate {
        let host_tree = self.host_accessibility_tree_update(viewport_width, viewport_height);
        self.merge_a11y_web_kit_primary(viewport_width, viewport_height, host_tree)
    }

    /// Route an accessibility action targeting an editor region or Layer-3 canvas node.
    pub(crate) fn apply_a11y_action(&mut self, target: u64, is_focus: bool) -> bool {
        self.host_apply_a11y_action(target, is_focus)
    }

    /// Activate a tool from the hidden a11y toolbar — mirrors the painted
    /// toolbar's `ToolbarHit::Tool` arm (tool write + shape-picker close).
    /// Retained for a future per-tool mirror node set; the v1 mirror only
    /// surfaces the toolbar as a single region (so this has no caller yet —
    /// it is parity surface mirrored from the native host + exercised by the
    /// tests below).
    #[allow(dead_code)]
    pub(crate) fn a11y_set_tool(&mut self, tool: op_editor_core::Tool) {
        a11y_regions::set_tool(&mut self.editor_state, tool);
        self.mark_dirty();
    }

    /// Focus the chat input from the hidden a11y mirror — mirrors
    /// `widget_host/click.rs` `AIChatHit::FocusInput` (focus + clear stale
    /// selections), plus the caret-blink anchor reset so the painted caret
    /// restarts its phase like a real click. Callers should `set_now_ms`
    /// first so the anchor is current.
    ///
    /// The chat action itself routes through the shared
    /// `apply_region_action`, so this is a mirror-facing entry point with
    /// no in-crate caller outside the tests below (same shape as
    /// [`Self::a11y_set_tool`]).
    #[allow(dead_code)]
    pub(crate) fn a11y_focus_chat_input(&mut self) {
        a11y_regions::focus_chat_input(&mut self.editor_state, self.now_ms);
        self.mark_dirty();
    }
}

#[cfg(test)]
#[path = "a11y_bridge_tests.rs"]
mod tests;
