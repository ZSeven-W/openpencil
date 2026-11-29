//! Shared Figma clipboard paste & node-ingestion flow for native and web hosts.
//!
//! Single-sources root-bounds centering, staged deep cloning with fresh IDs
//! (or collaboration ID allocator), selection update, and batched undo push.

use jian_ops_schema::node::PenNode;
use op_editor_core::{EditorState, NodeId, PenNodeExt};

use crate::widgets::host_canvas_geometry;

/// Insert nodes parsed from the Figma clipboard, centred on the viewport,
/// with fresh IDs, batched undo, and the pasted roots selected.
///
/// Calls `clone_node` for each incoming root so native/web can supply their
/// collaboration ID allocator or local monotonic ID counter. Returns
/// `Ok(true)` if nodes were pasted, `Ok(false)` if `nodes` was empty, or
/// `Err(E)` if `clone_node` failed (leaving the document untouched).
pub fn paste_figma_nodes_with<E>(
    state: &mut EditorState,
    nodes: &[PenNode],
    viewport_w: f32,
    viewport_h: f32,
    mut clone_node: impl FnMut(&PenNode, &mut std::collections::HashSet<NodeId>) -> Result<PenNode, E>,
) -> Result<bool, E> {
    if nodes.is_empty() {
        return Ok(false);
    }
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    for node in nodes {
        let b = op_editor_core::own_bounds(node);
        min_x = min_x.min(b.x);
        min_y = min_y.min(b.y);
        max_x = max_x.max(b.x + b.w);
        max_y = max_y.max(b.y + b.h);
    }
    if min_x > max_x {
        min_x = 0.0;
        min_y = 0.0;
        max_x = 0.0;
        max_y = 0.0;
    }
    let centre = host_canvas_geometry::canvas_centre_doc_point(state, viewport_w, viewport_h);
    let dx = centre.x as f64 - (min_x + max_x) / 2.0;
    let dy = centre.y as f64 - (min_y + max_y) / 2.0;

    let snap = state.snapshot_for_history();
    let mut taken = state.collect_node_ids();
    let mut new_ids = Vec::with_capacity(nodes.len());
    let mut clones = Vec::with_capacity(nodes.len());
    for node in nodes {
        let mut clone = clone_node(node, &mut taken)?;
        op_editor_core::walkers::translate_subtree(&mut clone, dx, dy);
        new_ids.push(NodeId::new(clone.base().id.clone()));
        clones.push(clone);
    }
    state.active_children_mut().extend(clones);
    if let Some(anchor) = new_ids.first().cloned() {
        state.set_single_selection(anchor);
        for id in new_ids.into_iter().skip(1) {
            state.toggle_selection(id);
        }
    }
    state.history_push_past(snap);
    Ok(true)
}
