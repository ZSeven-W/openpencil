//! Mouse-release handlers on `WidgetHostNative`.
//!
//! Split out of `input.rs` to respect the per-file line cap. Like the
//! press / cursor-move ladders these are strictly ordered: the first
//! live gesture claims the release, so the `take()` order below decides
//! which drag gets committed. `apply_release_with_viewport` is the full
//! path (marquee + layer-drop + chat snap need the viewport);
//! `apply_release` is the viewport-less variant that drops those.

use super::{DragState, WidgetHostNative};
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::host_surface_bridge::ImageCropHostExt;
use op_editor_ui::widgets::host_surface_bridge::SlideshowHostExt;
use op_editor_ui::Point2D;

impl WidgetHostNative {
    /// Mouse-release — ends active drag; chat-panel snaps corner.
    pub fn apply_release_with_viewport(&mut self, viewport_w: f32, viewport_h: f32) -> bool {
        self.apply_release_with_viewport_inner(viewport_w, viewport_h)
    }

    /// Timestamped release variant: `t_ms` is the gesture endpoint's
    /// factual monotonic timestamp. The release ladder runs
    /// byte-identically; only the live-preview pointer Up is stamped
    /// with it (see [`Self::apply_release_with_viewport_at`]'s sibling
    /// press/move variants for the clock contract). The scoped context
    /// is restored afterwards.
    pub fn apply_release_with_viewport_at(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
        t_ms: u64,
    ) -> bool {
        let previous = self.preview_event_time_ms.replace(t_ms);
        let changed = self.apply_release_with_viewport_inner(viewport_w, viewport_h);
        self.preview_event_time_ms = previous;
        changed
    }

    fn apply_release_with_viewport_inner(&mut self, viewport_w: f32, viewport_h: f32) -> bool {
        self.editor_state.editor_ui.hint_pointer_down = false;
        if op_editor_ui::widgets::canvas_prototype_connections::release(
            &mut self.editor_state,
            &self.layout_scene,
        ) {
            self.mark_dirty();
            return true;
        }
        if let Some(consumed) = self.try_release_kit_primary() {
            return consumed;
        }
        if let Some(consumed) = self.release_agent_settings_touch_gesture() {
            let pressed_released = self.release_pressed_feedback();
            return consumed || pressed_released;
        }
        if let Some(consumed) = self.release_touch_panel_gesture() {
            let pressed_released = self.release_pressed_feedback();
            return consumed || pressed_released;
        }
        let pressed_released = self.release_pressed_feedback();
        if self.release_works_reader(viewport_w, viewport_h) {
            return true;
        }
        if self.screen_switcher_release() {
            return true;
        }
        if self.preview_switcher_release() {
            return true;
        }
        // Presenting a deck: the toolbar's own release first, then the
        // board's click-to-advance. Both precede the runtime release below,
        // which a presentation never arms.
        if self.slideshow_toolbar_release() {
            return true;
        }
        if self.slideshow_board_release() {
            return true;
        }
        if self.preview.is_some() && self.drag.take().is_some() {
            return true;
        }
        // Live preview drag → pointer Up into the runtime.
        if self.preview_dispatch_release() {
            return true;
        }
        // The rail's slides tab — a row click frames its board, a row
        // drag reorders the deck. Both resolve here rather than on press
        // so a press that turned out to be a drag is not also a
        // navigation.
        if self.slides_panel_release(viewport_w, viewport_h) {
            return true;
        }
        // Pen owns the release while authoring (TS onMouseUp).
        if self.apply_pen_release() {
            return true;
        }
        // Drop color-picker drag.
        if self.editor_state.ui.color_picker.is_some() {
            self.editor_state.color_picker_set_drag(None);
            self.mark_dirty();
        }
        if self.editor_state.editor_ui.agent_settings_drag.is_some() {
            self.editor_state.editor_ui.agent_settings_drag = None;
            self.mark_dirty();
        }
        if self.panel_resize.take().is_some() {
            return true;
        }
        if op_editor_ui::widgets::layer_split_flow::release(&mut self.editor_state) {
            self.mark_dirty();
            return true;
        }
        if self.release_motion_timeline() {
            return true;
        }
        if self
            .editor_state
            .editor_ui
            .variables_column_drag
            .take()
            .is_some()
            || self.variables_resize.take().is_some()
        {
            return true;
        }
        if self.chat_resize.take().is_some() {
            return true;
        }
        if self.rotate_drag.take().is_some() {
            self.invalidate_live_scene_for_rebuild();
            return true;
        }
        if self.handle_drag.take().is_some() {
            self.invalidate_live_scene_for_rebuild();
            return true;
        }
        if self.create_drag.take().is_some() {
            // Switch back to Select for immediate shape refinement.
            self.editor_state.tool = op_editor_core::Tool::Select;
            self.invalidate_live_scene_for_rebuild();
            return true;
        }
        if self.finish_image_crop_drag() {
            return true;
        }
        if let Some(drag) = self.node_drag.take() {
            self.finish_node_drag_release(drag);
            return true;
        }
        if self.code_selection_drag.take().is_some() {
            return true;
        }
        if self.image_input_selection_drag.take().is_some() {
            return true;
        }
        if self.chat_input_selection_drag.take().is_some() {
            return true;
        }
        if self.chat_text_selection_drag.take().is_some() {
            return true;
        }
        if self.text_edit_selection_drag.take().is_some() {
            return true;
        }
        if let Some(drag) = self.path_anchor_drag.take() {
            // Push history only when the anchor actually moved.
            if drag.moved {
                self.editor_state.history_push_past(drag.pre_drag_snapshot);
                return true;
            }
            return false;
        }
        if let Some(drag) = self.arc_handle_drag.take() {
            // Commit history only when the arc actually changed.
            if drag.moved {
                self.editor_state.history_push_past(drag.pre_drag_snapshot);
                return true;
            }
            return false;
        }
        if self.design_md_drag.take().is_some() {
            // Position was updated live; release only ends the drag.
            return true;
        }
        if self.component_browser_drag.take().is_some() {
            return true;
        }
        if self.icon_picker_drag.take().is_some() {
            return true;
        }
        if self.image_adjustment_drag.take().is_some() {
            return true;
        }
        if self.effect_radius_drag.take().is_some() {
            return true;
        }
        if let Some(m) = self.marquee_drag.take() {
            self.commit_marquee_selection(m, viewport_w, viewport_h);
            return true;
        }
        if let Some(d) = self.layer_drag.take() {
            return self.commit_layer_drag(d, viewport_w, viewport_h);
        }
        if let Some(d) = self.chat_drag.take() {
            // Snap using the live expanded/collapsed panel size.
            let (panel_w, panel_h) = self.ai_chat_size();
            let center = Point2D::new(d.pos_x + panel_w / 2.0, d.pos_y + panel_h / 2.0);
            let (cx0, cy0, cw, ch) = self.canvas_region(viewport_w, viewport_h);
            self.editor_state.chat.anchor =
                op_editor_core::ChatAnchor::nearest(center, cx0, cy0, cw, ch);
            self.editor_state.chat.panel_position = None;
            self.mark_dirty();
            return true;
        }
        // The workspace dock-width drag ends on release (the width is
        // already clamped live).
        if self.release_workspace_drag() {
            return true;
        }
        let was_dragging = self.drag.is_some();
        self.drag = None;
        was_dragging || pressed_released
    }

    /// Viewport-less release variant — drops viewport-bound drags.
    /// Begin a canvas pan directly (middle-mouse press) — bypasses
    /// the tool branch; the shared cursor-move / release paths drive
    /// and end it like any pan drag.
    pub fn apply_pan_press(&mut self, x: f32, y: f32) -> bool {
        self.cancel_native_touch_gestures();
        if self.over_topmost_panel(x, y, self.last_viewport_w, self.last_viewport_h) {
            return true;
        }
        self.drag = Some(DragState {
            last_x: x,
            last_y: y,
        });
        true
    }

    pub fn apply_release(&mut self) -> bool {
        self.editor_state.editor_ui.hint_pointer_down = false;
        if op_editor_ui::widgets::canvas_prototype_connections::release(
            &mut self.editor_state,
            &self.layout_scene,
        ) {
            self.mark_dirty();
            return true;
        }
        if let Some(consumed) = self.release_agent_settings_touch_gesture() {
            let pressed_released = self.release_pressed_feedback();
            return consumed || pressed_released;
        }
        if let Some(consumed) = self.release_touch_panel_gesture() {
            let pressed_released = self.release_pressed_feedback();
            return consumed || pressed_released;
        }
        let pressed_released = self.release_pressed_feedback();
        // The slides tab needs a viewport to re-derive its row rects; the
        // cached one is what every other viewport-less path here uses, and
        // a row drag left open would strand the deck mid-reorder.
        if self.slides_panel_release(self.last_viewport_w, self.last_viewport_h) {
            return true;
        }
        // Pen owns the release while authoring (TS onMouseUp).
        if self.apply_pen_release() {
            return true;
        }
        if self.panel_resize.take().is_some() {
            return true;
        }
        if op_editor_ui::widgets::layer_split_flow::release(&mut self.editor_state) {
            self.mark_dirty();
            return true;
        }
        if self.release_motion_timeline() {
            return true;
        }
        if self
            .editor_state
            .editor_ui
            .variables_column_drag
            .take()
            .is_some()
            || self.variables_resize.take().is_some()
        {
            return true;
        }
        if self.chat_resize.take().is_some() {
            return true;
        }
        if self.rotate_drag.take().is_some() {
            self.invalidate_live_scene_for_rebuild();
            return true;
        }
        if self.handle_drag.take().is_some() {
            self.invalidate_live_scene_for_rebuild();
            return true;
        }
        if self.create_drag.take().is_some() {
            self.editor_state.tool = op_editor_core::Tool::Select;
            self.invalidate_live_scene_for_rebuild();
            return true;
        }
        if self.finish_image_crop_drag() {
            return true;
        }
        if let Some(drag) = self.node_drag.take() {
            self.finish_node_drag_release(drag);
            return true;
        }
        if self.code_selection_drag.take().is_some() {
            return true;
        }
        if self.image_input_selection_drag.take().is_some() {
            return true;
        }
        if self.chat_input_selection_drag.take().is_some() {
            return true;
        }
        if self.chat_text_selection_drag.take().is_some() {
            return true;
        }
        if self.text_edit_selection_drag.take().is_some() {
            return true;
        }
        if self.marquee_drag.take().is_some() {
            // No viewport: drop without committing.
            return true;
        }
        if self.layer_drag.take().is_some() {
            // No viewport: drop the candidate.
            return true;
        }
        // Commit path / arc history when the drag actually moved.
        if let Some(drag) = self.path_anchor_drag.take() {
            if drag.moved {
                self.editor_state.history_push_past(drag.pre_drag_snapshot);
            }
            return true;
        }
        if let Some(drag) = self.arc_handle_drag.take() {
            if drag.moved {
                self.editor_state.history_push_past(drag.pre_drag_snapshot);
            }
            return true;
        }
        // Chat drag without viewport — drop it (best effort).
        if self.chat_drag.take().is_some() {
            return true;
        }
        if self.release_works_reader(self.last_viewport_w, self.last_viewport_h) {
            return true;
        }
        if self.release_workspace_drag() {
            return true;
        }
        if self.design_md_drag.take().is_some() {
            return true;
        }
        if self.component_browser_drag.take().is_some() {
            return true;
        }
        if self.icon_picker_drag.take().is_some() {
            return true;
        }
        if self.image_adjustment_drag.take().is_some() {
            return true;
        }
        if self.effect_radius_drag.take().is_some() {
            return true;
        }
        let was_dragging = self.drag.is_some();
        self.drag = None;
        was_dragging || pressed_released
    }
}
