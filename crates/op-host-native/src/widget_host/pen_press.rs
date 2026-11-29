//! Pen-tool authoring + bezier path-editing dispatch.
//!
//! Carved out of `press.rs` / `input.rs` / `keyboard.rs` (all over
//! the 800-line cap) — those files keep 1-3-line hooks into here.
//!
//! TS sources ported verbatim:
//! - `apps/web/src/canvas/skia/skia-pen-tool.ts` — press-drag mints
//!   mirrored handles, click-on-first-anchor closes (≥ 3 anchors,
//!   8 px / zoom), Backspace pops the last anchor (lone anchor →
//!   cancel), double-click finishes, Escape cancels.
//! - `apps/web/src/canvas/skia/skia-interaction.ts:277-306` — Select
//!   tool hits path controls FIRST (before arc / resize / rotation);
//!   `:1356-1378` — Select-tool right-click on a path control opens
//!   the anchor menu, a miss closes it.
//! - `apps/web/src/canvas/skia/skia-canvas.tsx:38-71` — the menu's
//!   four actions route through `setPathPointType` /
//!   `resetPathPointHandles` and commit one history entry.
//!
//! Known cosmetic divergence: TS flips the hover cursor to `pointer`
//! over a path control (`skia-interaction.ts:1004-1009`); the native
//! anchor-hover path does not yet emit `CursorHint::Pointer`, so hovering
//! an anchor keeps the Move/Default cursor. Press routing is unaffected.
//!
//! Scope note: neither stack supports adding / removing anchors on a
//! COMMITTED path — TS's only anchor-count edits are Backspace during
//! authoring and the pen tool itself (`skia-pen-tool.ts`); the anchor
//! context menu edits point types only. Rust matches deliberately.

use super::WidgetHostNative;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::host_dispatch_bridge::PenHostExt;

/// TS `dblclick` stand-in: two presses within 400 ms and 4 screen px
/// finish the in-progress path (the browser event fires after the
/// second mousedown; here the second press is detected directly and
/// the anchor it would have added is skipped — TS pops that anchor in
/// `onDblClick`, so the net anchor set is identical).
const PEN_DOUBLE_CLICK_MS: u64 = 400;
const PEN_DOUBLE_CLICK_PX: f32 = 4.0;

impl WidgetHostNative {
    /// Pen authoring and committed-path anchor edits change `anchors`, `d`,
    /// and `closed`. Those fields are intentionally outside the M1
    /// deterministic property-diff set, so every native entry point uses one
    /// typed fail-closed policy seam while collaboration is bound.
    pub(in crate::widget_host) fn collab_allows_pen_path_mutation(&mut self) -> bool {
        self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::Unsupported(
            op_editor_core::CollabUnsupportedFeature::UnsupportedNodeProperty,
        ))
    }

    /// Canvas press with the Pen tool active. Order mirrors TS:
    /// anchor-edit hit first (idle pen only), then close-path /
    /// double-click-finish / add-anchor for an in-flight session.
    pub(in crate::widget_host) fn apply_pen_tool_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if !self.collab_allows_pen_path_mutation() {
            return true;
        }
        if self.editor_state.ui.pen_in_progress.is_none()
            && self.try_path_anchor_press(x, y, viewport_w, viewport_h)
        {
            return true;
        }
        let doc_point = canvas_geometry::canvas_doc_point_unclamped(&self.editor_state, x, y);
        let doc = (doc_point.x as f64, doc_point.y as f64);
        if self.editor_state.ui.pen_in_progress.is_some() {
            // 1. Click near the FIRST anchor (≥ 3 anchors) closes the
            //    path (TS skia-pen-tool.ts:71-79). Checked before the
            //    double-click so the second press of a double-click
            //    near the start still closes (TS event order).
            let zoom = self.editor_state.viewport.zoom;
            if self.editor_state.pen_close_hit(doc, zoom) {
                let _ = self.editor_state.finish_pen_path_with(true);
                self.mark_dirty();
                return true;
            }
            // 2. Double-click finishes the path open.
            let is_double = matches!(
                self.editor_state.ui.pen_last_press,
                Some((t, px, py)) if self.now_ms.saturating_sub(t) < PEN_DOUBLE_CLICK_MS
                    && (x - px).abs() < PEN_DOUBLE_CLICK_PX
                    && (y - py).abs() < PEN_DOUBLE_CLICK_PX
            );
            if is_double {
                let _ = self.editor_state.finish_pen_path_with(false);
                self.mark_dirty();
                return true;
            }
            // 3. Plain press appends an anchor (+ arms the handle drag).
            self.editor_state.add_pen_point(doc);
        } else {
            let result = if let Some(allocator) = self.collab_id_allocator.as_mut() {
                self.editor_state
                    .start_pen_path_with_allocator(allocator, doc)
            } else {
                Ok(self
                    .editor_state
                    .start_pen_path(&mut self.next_node_id, doc))
            };
            if let Err(error) = result {
                self.show_collab_id_error(error);
                return true;
            }
        }
        self.editor_state.ui.pen_last_press = Some((self.now_ms, x, y));
        self.mark_dirty();
        true
    }

    /// Cursor move while a pen session is in flight. `Some(consumed)`
    /// when the pen owns the move: a held press drags mirrored
    /// handles onto the just-placed anchor (TS `onMouseMove`,
    /// `skia-pen-tool.ts:94-114`); either way the rubber-band cursor
    /// updates.
    pub(in crate::widget_host) fn apply_pen_cursor_move(&mut self, x: f32, y: f32) -> Option<bool> {
        self.editor_state.ui.pen_in_progress.as_ref()?;
        if self.editor_state.ui.pen_dragging_handle && !self.collab_allows_pen_path_mutation() {
            return Some(true);
        }
        let doc = canvas_geometry::canvas_doc_point_unclamped(&self.editor_state, x, y);
        if self.editor_state.ui.pen_dragging_handle {
            let _ = self
                .editor_state
                .pen_drag_handle_to((doc.x as f64, doc.y as f64));
        }
        self.editor_state.ui.pen_cursor_doc = Some(doc);
        self.mark_dirty();
        Some(true)
    }

    /// Pointer release while a pen session is in flight — ends the
    /// handle drag (TS `onMouseUp` consumes whenever the pen is
    /// active).
    pub(in crate::widget_host) fn apply_pen_release(&mut self) -> bool {
        if self.editor_state.ui.pen_in_progress.is_none() {
            return false;
        }
        self.editor_state.pen_release();
        true
    }

    /// Enter while authoring — commits the in-flight pen path as an
    /// open path (TS `onKeyDown('Enter')` → `finalizePen(false)`).
    /// `None` when no session is active.
    pub(in crate::widget_host) fn apply_pen_enter(&mut self) -> Option<bool> {
        self.editor_state.ui.pen_in_progress.as_ref()?;
        if !self.collab_allows_pen_path_mutation() {
            return Some(true);
        }
        let ok = self.editor_state.finish_pen_path();
        if ok {
            self.mark_dirty();
        }
        Some(ok)
    }

    /// Backspace while authoring — pops the last anchor; a lone
    /// anchor cancels the whole path and returns to the Select tool
    /// (TS `cancel()`).
    pub(in crate::widget_host) fn apply_pen_backspace(&mut self) -> bool {
        if self.editor_state.ui.pen_in_progress.is_none() {
            return false;
        }
        if !self.collab_allows_pen_path_mutation() {
            return true;
        }
        let handled = self.editor_state.pen_backspace();
        if handled {
            if self.editor_state.ui.pen_in_progress.is_none() {
                self.editor_state.tool = op_editor_core::Tool::Select;
            }
            self.mark_dirty();
        }
        handled
    }

    /// Escape — closes the path-anchor menu first, then cancels an
    /// in-flight pen session (TS Escape CANCELS — the path is
    /// discarded, not committed — and lands on the Select tool).
    pub(in crate::widget_host) fn apply_pen_escape(&mut self) -> bool {
        if self.editor_state.ui.path_anchor_menu.take().is_some() {
            self.mark_dirty();
            return true;
        }
        if self.editor_state.ui.pen_in_progress.is_some() && !self.collab_allows_pen_path_mutation()
        {
            return true;
        }
        if self.editor_state.cancel_pen_path() {
            self.editor_state.tool = op_editor_core::Tool::Select;
            self.mark_dirty();
            return true;
        }
        false
    }

    /// Tool switch while authoring — TS `onToolChange` DISCARDS the
    /// in-progress path (it was never committed) unless the new tool
    /// is the Pen itself.
    pub(in crate::widget_host) fn cancel_pen_on_tool_switch(
        &mut self,
        new_tool: op_editor_core::Tool,
    ) -> bool {
        if !matches!(new_tool, op_editor_core::Tool::Pen)
            && self.editor_state.ui.pen_in_progress.is_some()
            && !self.collab_allows_pen_path_mutation()
        {
            return false;
        }
        if !matches!(new_tool, op_editor_core::Tool::Pen) {
            let _ = self.editor_state.cancel_pen_path();
        }
        true
    }
}
