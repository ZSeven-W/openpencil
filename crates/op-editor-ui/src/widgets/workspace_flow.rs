//! Shared generation-workspace chrome flow for native and web hosts.
//!
//! Single-sources workspace hit-test action routing, camera fits (AllBoards /
//! Overview / Single / LongPage), board stepping, quality-report node focus,
//! dock-width dragging, and hover tracking.

use op_editor_core::preview_slideshow::active_page_boards;
use op_editor_core::{
    EditorCommand, EditorState, EntrySurface, NodeId, WorkspaceHit, WorkspaceView,
};

use crate::layout_scene::LayoutScene;
use crate::widgets::host_canvas_geometry;
use crate::widgets::host_overlay_geometry::{zoom_to_fit, zoom_to_fit_node};
use crate::widgets::WorkspaceSurface;
use crate::{Point2D, Rect};

/// Live dock-width resize drag shared by native and web hosts.
#[derive(Debug, Clone, Copy)]
pub struct WorkspaceDockDrag {
    pub start_x: f32,
    pub start_w: f32,
}

/// Narrowest the generation workspace's conversation dock may be dragged.
pub const WORKSPACE_DOCK_MIN_WIDTH: f32 = 280.0;

/// Host follow-up after [`apply_workspace_hit`] executes all shared state
/// mutations for a [`WorkspaceHit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceActionFollowup {
    Handled,
    FitWorkspace,
    FrameBoard,
    Zoom { zoom_in: bool },
    Undo,
    Redo,
    StartDockDrag,
    ToggleDock,
    DrawerScrim,
    Professional,
    Play,
    Retry,
    DraftAction,
    FocusQuality { topic: usize, item: usize },
    UseVariant(usize),
    Share,
}

/// Clamp workspace board selection after undo/redo changes the page boards.
pub fn clamp_workspace_selection_after_history(state: &mut EditorState) {
    let count = active_page_boards(state).len();
    let workspace = &mut state.editor_ui.workspace;
    workspace.selected = workspace.selected.min(count.saturating_sub(1));
    if matches!(workspace.view, WorkspaceView::Single { .. }) {
        workspace.view = WorkspaceView::Single {
            index: workspace.selected,
        };
    }
}

/// Close the workspace quality report popover if `hit` landed outside it.
/// Returns whether `quality_open` was cleared.
pub fn dismiss_quality_report_if_outside(
    state: &mut EditorState,
    hit: Option<WorkspaceHit>,
) -> bool {
    if state.editor_ui.workspace.quality_open
        && !matches!(
            hit,
            Some(
                WorkspaceHit::QualityChip
                    | WorkspaceHit::QualityPanel
                    | WorkspaceHit::QualityItem { .. }
            )
        )
    {
        state.editor_ui.workspace.quality_open = false;
        return true;
    }
    false
}

/// Apply all host-agnostic state transitions for a [`WorkspaceHit`] and return
/// the follow-up action for the host.
pub fn apply_workspace_hit(
    state: &mut EditorState,
    hit: WorkspaceHit,
    now_ms: u64,
) -> WorkspaceActionFollowup {
    let board_count = active_page_boards(state).len();
    match hit {
        WorkspaceHit::Back | WorkspaceHit::ReturnEdit => {
            state.editor_ui.home.visible = true;
            state.editor_ui.entry_surface = EntrySurface::Home;
            WorkspaceActionFollowup::Handled
        }
        WorkspaceHit::Export => {
            state.editor_ui.open_export_dialog();
            WorkspaceActionFollowup::Handled
        }
        WorkspaceHit::Professional => WorkspaceActionFollowup::Professional,
        WorkspaceHit::ToggleDock => WorkspaceActionFollowup::ToggleDock,
        WorkspaceHit::DrawerScrim => WorkspaceActionFollowup::DrawerScrim,
        WorkspaceHit::DockResize => WorkspaceActionFollowup::StartDockDrag,
        WorkspaceHit::View(view) => {
            let workspace = &mut state.editor_ui.workspace;
            let selected = workspace.selected;
            workspace.view = match view {
                WorkspaceView::Single { .. } => WorkspaceView::Single {
                    index: selected.min(board_count.saturating_sub(1)),
                },
                other => other,
            };
            WorkspaceActionFollowup::FitWorkspace
        }
        WorkspaceHit::Prev | WorkspaceHit::Next => {
            let delta = if matches!(hit, WorkspaceHit::Prev) {
                -1
            } else {
                1
            };
            if state.editor_ui.workspace.step_selected(delta, board_count) {
                WorkspaceActionFollowup::FrameBoard
            } else {
                WorkspaceActionFollowup::Handled
            }
        }
        WorkspaceHit::ZoomOut | WorkspaceHit::ZoomIn => WorkspaceActionFollowup::Zoom {
            zoom_in: matches!(hit, WorkspaceHit::ZoomIn),
        },
        WorkspaceHit::ZoomFit => WorkspaceActionFollowup::FitWorkspace,
        WorkspaceHit::Undo => {
            state.chat.focused = false;
            WorkspaceActionFollowup::Undo
        }
        WorkspaceHit::Redo => {
            state.chat.focused = false;
            WorkspaceActionFollowup::Redo
        }
        WorkspaceHit::Thumb(index) => {
            let moved = {
                let workspace = &mut state.editor_ui.workspace;
                let before = (workspace.selected, workspace.view);
                workspace.select_board(index, board_count);
                before != (workspace.selected, workspace.view)
            };
            if moved {
                WorkspaceActionFollowup::FrameBoard
            } else {
                WorkspaceActionFollowup::Handled
            }
        }
        WorkspaceHit::Overview => {
            let workspace = &mut state.editor_ui.workspace;
            workspace.view = if workspace.view == WorkspaceView::Overview {
                WorkspaceView::Single {
                    index: workspace.selected,
                }
            } else {
                WorkspaceView::Overview
            };
            WorkspaceActionFollowup::FitWorkspace
        }
        WorkspaceHit::Play => WorkspaceActionFollowup::Play,
        WorkspaceHit::Retry => WorkspaceActionFollowup::Retry,
        WorkspaceHit::DraftAction => WorkspaceActionFollowup::DraftAction,
        WorkspaceHit::QualityChip => {
            let workspace = &mut state.editor_ui.workspace;
            workspace.quality_open = !workspace.quality_open;
            WorkspaceActionFollowup::Handled
        }
        WorkspaceHit::QualityPanel => WorkspaceActionFollowup::Handled,
        WorkspaceHit::QualityItem { topic, item } => {
            WorkspaceActionFollowup::FocusQuality { topic, item }
        }
        WorkspaceHit::UseVariant(index) => WorkspaceActionFollowup::UseVariant(index),
        WorkspaceHit::Share => WorkspaceActionFollowup::Share,
        WorkspaceHit::MakeSame => {
            state.editor_ui.begin_make_same(now_ms);
            WorkspaceActionFollowup::Handled
        }
    }
}

/// Select the node referenced by a quality-report item. Returns the selected
/// `node_id` so the caller can refresh its layout scene and zoom to it.
pub fn select_quality_item_node(
    state: &mut EditorState,
    topic: usize,
    item: usize,
) -> Option<String> {
    let node_id = state
        .editor_ui
        .workspace
        .quality
        .as_ref()
        .and_then(|report| report.remaining_item(topic, item))
        .and_then(|entry| entry.node_id.clone())?;
    let selected = state.apply(EditorCommand::SetSelection {
        node_id: NodeId::new(node_id.clone()),
    });
    selected.then_some(node_id)
}

/// Frame the currently selected deck board in `layout_scene`.
pub fn frame_workspace_board(
    state: &mut EditorState,
    layout_scene: &LayoutScene,
    viewport_w: f32,
    viewport_h: f32,
) {
    let board_id = active_page_boards(state)
        .get(state.editor_ui.workspace.selected)
        .cloned();
    if let Some(id) = board_id {
        zoom_to_fit_node(state, layout_scene, &id, viewport_w, viewport_h);
    }
}

/// Apply the camera fit for the workspace's active [`WorkspaceView`].
pub fn apply_workspace_fit(
    state: &mut EditorState,
    layout_scene: &LayoutScene,
    viewport_w: f32,
    viewport_h: f32,
) {
    let view = state.editor_ui.workspace.view;
    let boards = active_page_boards(state);
    match view {
        WorkspaceView::AllBoards | WorkspaceView::Overview => {
            zoom_to_fit(state, layout_scene, viewport_w, viewport_h);
        }
        WorkspaceView::Single { index } => {
            if let Some(id) = boards.get(index).or_else(|| boards.first()).cloned() {
                zoom_to_fit_node(state, layout_scene, &id, viewport_w, viewport_h);
            }
        }
        WorkspaceView::LongPage => {
            fit_workspace_long_page(
                state,
                layout_scene,
                boards.first().cloned(),
                viewport_w,
                viewport_h,
            );
        }
    }
}

/// LongPage fit: match the board WIDTH to the canvas width minus 48 px and
/// centre it vertically so vertical wheel motion pans cleanly.
pub fn fit_workspace_long_page(
    state: &mut EditorState,
    layout_scene: &LayoutScene,
    board_id: Option<String>,
    viewport_w: f32,
    viewport_h: f32,
) {
    let Some(id) = board_id else {
        return;
    };
    let Some(bounds) = layout_scene
        .active_page()
        .and_then(|page| page.find(&id))
        .map(|node| node.bounds)
    else {
        return;
    };
    let bounds: Rect = bounds;
    if bounds.size.x <= 0.0 {
        return;
    }
    let (_, canvas_y, _, _) = host_canvas_geometry::canvas_region(state, viewport_w, viewport_h);
    let fit = crate::widgets::missing_fonts_notice::fit_canvas_rect(state, viewport_w, viewport_h);
    let (canvas_w, canvas_h) = (fit.size.x, fit.size.y);
    let viewport = &mut state.viewport;
    viewport.zoom = ((canvas_w - 48.0) / bounds.size.x).clamp(
        op_editor_core::Viewport::MIN_ZOOM,
        op_editor_core::Viewport::MAX_ZOOM,
    );
    let centre_x = bounds.origin.x + bounds.size.x / 2.0;
    let centre_y = bounds.origin.y + bounds.size.y / 2.0;
    viewport.pan_x = canvas_w / 2.0 - centre_x * viewport.zoom;
    viewport.pan_y = fit.origin.y - canvas_y + canvas_h / 2.0 - centre_y * viewport.zoom;
}

/// Apply an active workspace dock resize drag at cursor `x`.
pub fn apply_dock_drag(state: &mut EditorState, drag: WorkspaceDockDrag, x: f32) {
    let width = (drag.start_w + (x - drag.start_x)).clamp(
        WORKSPACE_DOCK_MIN_WIDTH,
        op_editor_core::LAYER_PANEL_MAX_WIDTH,
    );
    state.editor_ui.set_layer_panel_width(width);
}

/// Update workspace chrome hover for `point`. Returns `None` if the workspace
/// surface cannot lay out, otherwise `Some((over_chrome, changed))`.
pub fn cursor_move_workspace_hover(
    state: &mut EditorState,
    viewport_w: f32,
    viewport_h: f32,
    point: Point2D,
    now_ms: u64,
) -> Option<(bool, bool)> {
    let surface = WorkspaceSurface::for_editor_at(state, now_ms)?;
    let layout = surface.layout(viewport_w, viewport_h);
    let next = surface.hit_test_layout(&layout, point);
    let changed = state.editor_ui.workspace.hover != next;
    if changed {
        state.editor_ui.workspace.hover = next;
    }
    Some((next.is_some(), changed))
}
