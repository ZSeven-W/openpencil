//! Shared pen-tool and committed-path anchor editing flows.
//!
//! Single-sources path-anchor drag setup/move, anchor context-menu opening,
//! menu press classification/action execution, and menu hover tracking that
//! were previously duplicated verbatim across `op-host-native` and `op-host-web`.

use jian_ops_schema::node::PenPathPointType;
use op_editor_core::host_drag_state::{AnchorDragTarget, PathAnchorDragState};
use op_editor_core::pen::PathHandleSide;
use op_editor_core::{EditorState, NodeId, PathAnchorMenuState, Tool};

use crate::layout_scene::LayoutScene;
use crate::widgets::host_canvas_geometry as canvas_geometry;
use crate::widgets::path_anchor_context_menu::{
    MenuHit, PathAnchorContextMenu, PathAnchorMenuAction,
};
use crate::Point2D;

/// Construct a [`PathAnchorDragState`] for a pressed path anchor or bezier
/// handle on the selected Path node.
pub fn begin_path_anchor_drag(
    state: &EditorState,
    scene: &LayoutScene,
    node_id: &str,
    anchor_index: usize,
    target: AnchorDragTarget,
    point: Point2D,
    shift_held: bool,
) -> PathAnchorDragState {
    let doc_point = canvas_geometry::canvas_doc_point_unclamped(state, point.x, point.y);
    let ec_id = NodeId::new(node_id);
    let scene_node = scene.active_page().and_then(|page| page.find(node_id));
    // Un-rotate the press cursor into the node's local frame so move deltas
    // are measured in the same unrotated coordinate space as stored anchors.
    let start_doc = match scene_node.filter(|node| node.rotation.abs() > f32::EPSILON) {
        Some(node) => {
            let bounds = node.aggregate_bounds();
            let centre = Point2D::new(
                bounds.origin.x + bounds.size.x / 2.0,
                bounds.origin.y + bounds.size.y / 2.0,
            );
            crate::widgets::rotate_point(doc_point, centre, -node.rotation)
        }
        None => doc_point,
    };
    let anchor_doc = scene_node
        .and_then(|node| {
            node.path_anchors
                .get(anchor_index)
                .map(|anchor| anchor.pos)
                .or_else(|| node.points.get(anchor_index).copied())
        })
        .unwrap_or(start_doc);
    let grab_offset = match target {
        AnchorDragTarget::Handle(side) => scene_node
            .and_then(|node| node.path_anchors.get(anchor_index))
            .and_then(|anchor| match side {
                PathHandleSide::In => anchor.handle_in,
                PathHandleSide::Out => anchor.handle_out,
            })
            .map(|abs| Point2D::new(abs.x - anchor_doc.x, abs.y - anchor_doc.y)),
        AnchorDragTarget::Anchor => None,
    };
    PathAnchorDragState {
        node_id: ec_id,
        anchor_index,
        target,
        anchor_doc,
        start_doc,
        grab_offset,
        shift: shift_held,
        moved: false,
        pre_drag_snapshot: state.snapshot_for_history(),
    }
}

/// Apply one cursor-move step for an in-flight path-anchor or bezier-handle
/// drag. Returns `true` when the document mutated (caller should `mark_dirty`).
pub fn step_path_anchor_drag_move(
    state: &mut EditorState,
    scene: &LayoutScene,
    drag: &mut PathAnchorDragState,
    point: Point2D,
) -> bool {
    let doc = canvas_geometry::canvas_doc_point_unclamped(state, point.x, point.y);
    let id = drag.node_id.clone();
    let idx = drag.anchor_index;
    let local = match scene
        .active_page()
        .and_then(|page| page.find(id.as_str()))
        .filter(|node| node.rotation.abs() > f32::EPSILON)
        .map(|node| (node.rotation, node.aggregate_bounds()))
    {
        Some((rot, bounds)) => {
            let centre = Point2D::new(
                bounds.origin.x + bounds.size.x / 2.0,
                bounds.origin.y + bounds.size.y / 2.0,
            );
            crate::widgets::rotate_point(doc, centre, -rot)
        }
        None => doc,
    };
    let delta = (
        (local.x - drag.start_doc.x) as f64,
        (local.y - drag.start_doc.y) as f64,
    );
    let is_move = delta.0.abs() > 0.001 || delta.1.abs() > 0.001;
    if !(is_move || drag.moved) {
        return false;
    }
    match (drag.target, drag.grab_offset) {
        (AnchorDragTarget::Anchor, _) => {
            state.set_path_anchor_position(
                id,
                idx,
                (
                    drag.anchor_doc.x as f64 + delta.0,
                    drag.anchor_doc.y as f64 + delta.1,
                ),
            );
        }
        (AnchorDragTarget::Handle(side), Some(grab)) => {
            state.move_path_anchor_handle_ts(
                &id,
                idx,
                side,
                (grab.x as f64 + delta.0, grab.y as f64 + delta.1),
            );
        }
        (AnchorDragTarget::Handle(side), None) => {
            if !drag.moved {
                let pt = if drag.shift {
                    PenPathPointType::Independent
                } else {
                    PenPathPointType::Mirrored
                };
                state.set_path_anchor_point_type(id.clone(), idx, pt);
            }
            let offset = (
                (local.x - drag.anchor_doc.x) as f64,
                (local.y - drag.anchor_doc.y) as f64,
            );
            state.set_path_anchor_handle(id, idx, side, Some(offset));
        }
    }
    drag.moved = true;
    true
}

/// Outcome of right-clicking over the canvas with the Select tool to open or
/// dismiss the path-anchor context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPathAnchorMenuOutcome {
    /// Not applicable (non-Select tool, outside canvas, or miss with no open menu).
    Ignored,
    /// Missed every anchor while an old menu was open (menu closed; mark dirty, do not consume).
    ClosedExisting,
    /// Hit an anchor: selected the path and opened the context menu (mark dirty and consume).
    Opened,
}

/// Whether a right-press at `(x, y)` is eligible to hit-test path anchors
/// (Select tool active and pointer over canvas). Callers check this before
/// calling `refresh_layout_scene()` so right-clicking a layer row never
/// forces an unnecessary canvas scene rebuild.
pub fn can_open_path_anchor_menu(
    state: &EditorState,
    point: Point2D,
    viewport_w: f32,
    viewport_h: f32,
) -> bool {
    matches!(state.tool, Tool::Select)
        && canvas_geometry::over_canvas(state, point.x, point.y, viewport_w, viewport_h)
}

/// Handle a right-press on the canvas for opening/dismissing the path-anchor
/// context menu. Caller checks [`can_open_path_anchor_menu`] and refreshes
/// `scene` beforehand.
pub fn try_open_path_anchor_menu(
    state: &mut EditorState,
    scene: &LayoutScene,
    point: Point2D,
    viewport_w: f32,
    viewport_h: f32,
) -> OpenPathAnchorMenuOutcome {
    if !can_open_path_anchor_menu(state, point, viewport_w, viewport_h) {
        return OpenPathAnchorMenuOutcome::Ignored;
    }
    if let Some((node_id, anchor_index, _)) =
        canvas_geometry::path_anchor_hit(state, scene, point.x, point.y, viewport_w, viewport_h)
    {
        let ec_id = NodeId::new(&node_id);
        state.set_single_selection(ec_id.clone());
        state.ui.path_anchor_menu = Some(PathAnchorMenuState {
            node_id: ec_id,
            anchor_index,
            x: point.x,
            y: point.y,
            menu: Default::default(),
        });
        return OpenPathAnchorMenuOutcome::Opened;
    }
    if state.ui.path_anchor_menu.take().is_some() {
        return OpenPathAnchorMenuOutcome::ClosedExisting;
    }
    OpenPathAnchorMenuOutcome::Ignored
}

/// Outcome of pressing while the path-anchor context menu is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathAnchorMenuPressOutcome {
    /// Menu was not open.
    Inactive,
    /// Press landed on interior padding or an inert row; consume without closing.
    Swallow,
    /// Press landed outside the menu; menu has been closed (mark dirty, return `false`).
    ClosedOutside,
    /// User chose a menu row; host gates collab if applicable, then calls
    /// [`apply_path_anchor_menu_action`].
    Action {
        node_id: NodeId,
        anchor_index: usize,
        action: PathAnchorMenuAction,
    },
}

/// Hit-test a press against the open path-anchor context menu.
pub fn press_path_anchor_menu(
    state: &mut EditorState,
    point: Point2D,
) -> PathAnchorMenuPressOutcome {
    let Some(menu_state) = state.ui.path_anchor_menu.clone() else {
        return PathAnchorMenuPressOutcome::Inactive;
    };
    let menu = PathAnchorContextMenu::for_state(state, menu_state.clone());
    let action = match menu.hit(point) {
        MenuHit::Row(_) => menu.hit_test(point),
        MenuHit::Inside => return PathAnchorMenuPressOutcome::Swallow,
        MenuHit::Outside => {
            state.ui.path_anchor_menu = None;
            return PathAnchorMenuPressOutcome::ClosedOutside;
        }
    };
    let Some(action) = action else {
        return PathAnchorMenuPressOutcome::Swallow;
    };
    PathAnchorMenuPressOutcome::Action {
        node_id: menu_state.node_id,
        anchor_index: menu_state.anchor_index,
        action,
    }
}

/// Execute a chosen [`PathAnchorMenuAction`], push a single history entry when
/// changed, re-select the path, and close the menu.
pub fn apply_path_anchor_menu_action(
    state: &mut EditorState,
    node_id: NodeId,
    anchor_index: usize,
    action: PathAnchorMenuAction,
) {
    let snap = state.snapshot_for_history();
    let changed = match action {
        PathAnchorMenuAction::Corner => {
            state.set_path_anchor_point_type_ts(&node_id, anchor_index, PenPathPointType::Corner)
        }
        PathAnchorMenuAction::Mirrored => {
            state.set_path_anchor_point_type_ts(&node_id, anchor_index, PenPathPointType::Mirrored)
        }
        PathAnchorMenuAction::Independent => state.set_path_anchor_point_type_ts(
            &node_id,
            anchor_index,
            PenPathPointType::Independent,
        ),
        PathAnchorMenuAction::Reset => state.reset_path_anchor_handles(&node_id, anchor_index),
    };
    if changed {
        state.history_push_past(snap);
        state.set_single_selection(node_id);
    }
    state.ui.path_anchor_menu = None;
}

/// Update row hover for the open path-anchor context menu.
/// Returns `true` when hover changed.
pub fn update_path_anchor_menu_hover(state: &mut EditorState, point: Point2D) -> bool {
    let Some(menu_state) = state.ui.path_anchor_menu.clone() else {
        return false;
    };
    let menu = PathAnchorContextMenu::for_state(state, menu_state.clone());
    let new_hover = menu.hovered_row_at(point);
    if new_hover != menu_state.menu.hover {
        let mut next = menu_state;
        next.menu.hover = new_hover;
        state.ui.path_anchor_menu = Some(next);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_menu_press_and_hover_are_noops() {
        let mut state = EditorState::starter();
        let pt = Point2D::new(40.0, 40.0);
        assert_eq!(
            press_path_anchor_menu(&mut state, pt),
            PathAnchorMenuPressOutcome::Inactive
        );
        assert!(!update_path_anchor_menu_hover(&mut state, pt));
    }
}
