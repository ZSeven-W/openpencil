//! Canvas selection semantics (one-level drill on double-click) + the
//! node-drag release commit (auto-layout reorder / cross-container
//! reparenting).
//!
//! The pure selection transitions live in
//! `op_editor_core::host_drag_transitions` and the drop-policy /
//! preview pipeline in `op_editor_ui::widgets::drag_flow`; this module
//! is the native platform glue (scene refresh + cache invalidation +
//! layout transitions + layer-panel scrolling + the hover-probe cache).
//!
//! TS sources: `skia-interaction.ts:1182-1256` (`handleDragEnd`),
//! `:1262-1294` (double-click enter-group) and
//! `op_editor_core::selection_resolve`.

use super::{NodeDragState, WidgetHostNative};
use op_editor_core::host_drag_transitions as core_drag;
use op_editor_core::NodeId;
use op_editor_ui::widgets::drag_flow;
use op_editor_ui::widgets::host_surface_bridge::ImageCropHostExt;
use op_editor_ui::widgets::CanvasNodeDragOverlay;

#[cfg(test)]
thread_local! {
    static DROP_INDEX_BUILD_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::widget_host) fn reset_drop_index_build_count() {
    DROP_INDEX_BUILD_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(in crate::widget_host) fn drop_index_build_count() -> usize {
    DROP_INDEX_BUILD_COUNT.with(std::cell::Cell::get)
}

impl WidgetHostNative {
    /// Select-tool press over a resolved root-to-deepest hit path.
    /// A plain click selects the current level's primary node; a
    /// double-click drills exactly one level to the child under the
    /// pointer. The primary then becomes the entered sibling scope.
    /// This is the same hierarchy Pencil exposes with a solid primary
    /// hover outline and dashed direct-child guides.
    pub(in crate::widget_host) fn apply_canvas_node_press(
        &mut self,
        hit_path: Vec<NodeId>,
        x: f32,
        y: f32,
        text_edit_was_active: bool,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let Some(resolved) = core_drag::resolve_canvas_press(
            &mut self.editor_state,
            &hit_path,
            self.now_ms,
            self.shift_held,
        ) else {
            return false;
        };
        if let Some(editing) = self.editor_state.editor_ui.image_crop_editing.clone() {
            // A crop can be selected directly from the Layer panel while its
            // ancestors remain the canvas depth resolver's primary target.
            // The rendered hit path is authoritative: any descendant hit
            // inside the editing node should pan that node's bitmap.
            if hit_path.contains(&editing)
                && self.start_active_image_crop_drag(&editing, &hit_path, x, y)
            {
                return true;
            }
            // A press on another node exits the dedicated crop editor, then
            // continues through ordinary selection/drag routing.
            self.exit_image_crop_edit();
        }
        if resolved.is_double
            && !text_edit_was_active
            && resolved.selected_crop_is_deepest
            && self.enter_selected_image_crop_edit()
        {
            return true;
        }
        match drag_flow::resolve_canvas_press_action(
            &mut self.editor_state,
            resolved,
            &hit_path,
            text_edit_was_active,
            self.shift_held,
            self.now_ms,
        ) {
            drag_flow::CanvasPressResolution::DeepestTextEdit
            | drag_flow::CanvasPressResolution::EnteredChildScope => {
                self.last_hover_probe = None;
                self.scroll_layer_panel_selection_into_view(viewport_width, viewport_height);
                self.mark_dirty();
            }
            drag_flow::CanvasPressResolution::StartedPrimaryTextEdit => {
                self.mark_dirty();
            }
            drag_flow::CanvasPressResolution::Selected { should_start_drag } => {
                self.scroll_layer_panel_selection_into_view(viewport_width, viewport_height);
                if should_start_drag {
                    self.start_node_drag(x, y);
                }
            }
        }
        true
    }

    /// Open a fresh node-drag gesture, snapshotting history so the whole
    /// drag undoes as one step.
    pub(in crate::widget_host) fn start_node_drag(&mut self, x: f32, y: f32) {
        self.editor_state.commit_history();
        self.canvas_drop_index = None;
        self.option_drag_source_ids.clear();
        self.node_drag = Some(NodeDragState {
            last_screen_x: x,
            last_screen_y: y,
            press_screen_x: x,
            press_screen_y: y,
            moved: false,
            total_dx: 0.0,
            total_dy: 0.0,
            overlay_bounds: None,
        });
    }

    pub(in crate::widget_host) fn update_node_drag_preview(&mut self, drag: &NodeDragState) {
        drag_flow::refresh_drop_indicator(
            &mut self.editor_state,
            &self.layout_scene,
            drag.total_dx,
            drag.total_dy,
            &self.option_drag_source_ids,
        );
    }

    pub(in crate::widget_host) fn apply_live_node_drag_preview(&mut self, drag: &NodeDragState) {
        if !self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::NodeMove) {
            return;
        }
        if self.editor_state.selection_count() != 1 {
            self.update_node_drag_preview(drag);
            return;
        }
        self.refresh_layout_scene();
        let id = self.editor_state.selection.anchor.clone();
        if self.ensure_canvas_drop_index(&id).is_none() {
            self.editor_state.editor_ui.canvas_drop_indicator = None;
            return;
        }
        let Some(index) = self.canvas_drop_index.as_ref() else {
            return;
        };
        let Some(preview) = drag_flow::apply_live_drag_preview_indexed(
            &mut self.editor_state,
            &self.layout_scene,
            index,
            &id,
            drag.total_dx,
            drag.total_dy,
        ) else {
            return;
        };
        if preview.mutated {
            self.canvas_drop_index = None;
            // Drag history advances the document revision when the gesture
            // starts, before this live reorder mutates the tree. Invalidate the
            // revision-keyed scene cache so sibling reflow observes the new
            // order instead of reusing the pre-mutation scene.
            self.scene_cache.invalidate();
            self.mark_dirty();
            if let Some(before_scene) = preview.before_scene {
                self.start_layout_transition_from_scene_excluding(before_scene, &id);
            }
        }
        if let Some(active_drag) = self.node_drag.as_mut() {
            active_drag.overlay_bounds = preview.overlay_bounds;
        }
    }

    /// Finalize a released node drag (drop commit + layout transition).
    pub(in crate::widget_host) fn finish_node_drag_release(&mut self, drag: NodeDragState) {
        self.canvas_drop_index = None;
        self.refresh_layout_scene();
        let before_scene = self.layout_scene.clone();
        let prep =
            drag_flow::prepare_node_drag_release(&mut self.editor_state, drag.overlay_bounds);
        if prep.should_commit_drop {
            let _ = self.commit_node_drag(&drag);
        }
        self.option_drag_source_ids.clear();
        self.mark_dirty();
        if prep.should_commit_drop {
            self.start_layout_transition_from_scene(before_scene);
        } else {
            self.refresh_layout_scene();
            if let Some((node_id, bounds)) = prep.release_overlay {
                self.start_layout_transition_from_bounds(&node_id, bounds);
            }
        }
        self.mark_dirty();
    }

    pub(in crate::widget_host) fn node_drag_overlay_for_paint(
        &self,
    ) -> Option<CanvasNodeDragOverlay> {
        let drag = self.node_drag?;
        let overlay_bounds = drag.overlay_bounds?;
        let node_id = self.editor_state.selection.anchor.clone();
        Some(CanvasNodeDragOverlay {
            node_id: node_id.as_str().to_string(),
            target_origin_doc: overlay_bounds.origin,
        })
    }

    /// Node-drag release commit: a node dropped into another container
    /// reparents there; a node dropped outside every container becomes
    /// a page root; a child dropped within an auto-layout parent
    /// re-inserts at the midpoint-derived sibling index. Free-layout
    /// children were already translated live.
    pub(in crate::widget_host) fn commit_node_drag(&mut self, drag: &NodeDragState) -> bool {
        if !drag.moved {
            return false;
        }
        if !self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::NodeMove) {
            return false;
        }
        // Free-node translations were committed live into the doc;
        // re-derive the scene so the policy reads dropped positions.
        self.refresh_layout_scene();
        let mutated = drag_flow::commit_node_drag(
            &mut self.editor_state,
            &self.layout_scene,
            drag.total_dx,
            drag.total_dy,
            &self.option_drag_source_ids,
        );
        if mutated {
            self.canvas_drop_index = None;
            // The drag snapshot already consumed this gesture's document
            // revision, so the final tree mutation must invalidate the scene
            // cache explicitly.
            self.scene_cache.invalidate();
            self.mark_dirty();
        }
        mutated
    }

    fn ensure_canvas_drop_index(&mut self, dragged_id: &NodeId) -> Option<()> {
        let matches = self.canvas_drop_index.as_ref().is_some_and(|index| {
            index.matches(
                &self.editor_state,
                &self.layout_scene,
                dragged_id,
                &self.option_drag_source_ids,
            )
        });
        if matches {
            return Some(());
        }
        #[cfg(test)]
        DROP_INDEX_BUILD_COUNT.with(|count| count.set(count.get() + 1));
        self.canvas_drop_index = drag_flow::build_canvas_drop_index(
            &self.editor_state,
            &self.layout_scene,
            dragged_id,
            &self.option_drag_source_ids,
        );
        self.canvas_drop_index.as_ref().map(|_| ())
    }
}
