use super::{
    enabled, square, tools, CanvasViewport, EditorState, Geometry, Icon, LayoutScene, LinkKind,
    PaintCx, Point2D, Rect,
};
use crate::widgets::editor_state_ext::{theme_for, translate};
use crate::widgets::tooltip::{
    paint_tooltip, TooltipPlacement, TOOLTIP_ANCHOR_GAP, TOOLTIP_HEIGHT,
};
use crate::widgets::top_bar_tooltip::TOOLTIP_DWELL_MS;
use op_editor_core::editor_ui_state::EditorUiState;
use op_editor_core::prototype::PrototypeHover;

fn eligible(ui: &EditorUiState) -> bool {
    !ui.touch_chrome()
        && !ui.hint_pointer_down
        && !ui.prototype.menu_open
        && !ui.preview.mode
        && !ui.workspace.visible
        && !ui.works_reader_visible()
        && ui.prototype.drag.is_none()
        && ui.pressed_button.is_none()
        && !ui.file_menu_open
        && !ui.shape_picker.open
        && !ui.variables_panel_open
        && !ui.design_md_panel.open
        && !ui.agent_settings_open
        && !ui.chat_model_picker.open
        && ui.layer_context_menu.is_none()
        && !ui.collab.panel.open
}

pub(crate) fn hit(
    state: &EditorState,
    scene: &LayoutScene,
    canvas: Rect,
    point: Point2D,
) -> Option<(Point2D, &'static str)> {
    let ui = &state.editor_ui;
    if !enabled(state)
        || !eligible(ui)
        || !canvas.contains(point)
        || state.ui.layer_rename.is_some()
    {
        return None;
    }
    let selected = ui
        .prototype
        .selected
        .as_ref()
        .filter(|link| state.selection.is_empty() && link.editable());
    if selected.is_none() && state.selection_count() != 1 {
        return None;
    }
    let view = CanvasViewport::from_editor(state, scene);
    if view.node_drag_overlay.is_some() {
        return None;
    }
    let page = scene.active_page()?;
    let origin = view.viewport_origin(canvas);
    let zoom = view.viewport.zoom;
    let mut geometry = Geometry::default();
    let mut include = |id: &str| {
        let node = page.find(id).filter(|node| !node.hidden)?;
        let bounds = node.aggregate_bounds();
        geometry.rects.insert(
            node.id.as_str(),
            Rect::xywh(
                origin.x + bounds.origin.x * zoom,
                origin.y + bounds.origin.y * zoom,
                bounds.size.x * zoom,
                bounds.size.y * zoom,
            ),
        );
        Some(())
    };
    if let Some(link) = selected {
        include(link.source.as_str())?;
        include(link.target.as_str())?;
    } else {
        include(state.selection.anchor.as_str())?;
    }
    if let Some(handles) = geometry.handles(state) {
        for (center, note) in handles {
            if square(center, 12.).contains(point) {
                return Some((
                    center,
                    if note {
                        "flow.dragNote"
                    } else {
                        "flow.dragJump"
                    },
                ));
            }
        }
    }
    let link = selected?;
    let geometry = Geometry::new(&view, canvas);
    let links = op_editor_core::prototype::connections(&state.prototype_roots());
    let paths = geometry.paths(&links, state.editor_ui.connection_visibility());
    let (_, path) = paths.iter().find(|(item, _)| *item == link)?;
    let scale = super::label_scale(state, geometry.zoom);
    for (center, icon) in tools(link, path, canvas, scale) {
        if !square(center, 13.).contains(point) {
            continue;
        }
        let label = match (&link.kind, icon) {
            (LinkKind::Annotation { style, .. }, Icon::Minus) => {
                if style.dashed {
                    "flow.solid"
                } else {
                    "flow.dashed"
                }
            }
            (LinkKind::Annotation { style, .. }, Icon::ArrowRight) => {
                if style.arrow {
                    "flow.dot"
                } else {
                    "flow.arrow"
                }
            }
            (_, Icon::Pencil) => "flow.edit",
            (_, Icon::RotateCw) => "flow.resetCurve",
            (_, Icon::Trash) if ui.prototype.selected_waypoint.is_some() => "flow.deleteWaypoint",
            (LinkKind::Annotation { .. }, Icon::Trash) => "flow.deleteNote",
            (_, Icon::Trash) => "flow.deleteJump",
            _ => return None,
        };
        return Some((center, label));
    }
    if link.annotation() && super::layout::label_rect(link, path.middle, scale).contains(point) {
        return None;
    }
    for handle in super::layout::handles(link, path) {
        if square(handle, 8.).contains(point) {
            let hint = if link.routing.via.is_empty() {
                "flow.addWaypoint"
            } else {
                "flow.moveWaypoint"
            };
            return Some((handle, hint));
        }
    }
    None
}

pub fn update(
    state: &mut EditorState,
    scene: &LayoutScene,
    viewport: Point2D,
    point: Point2D,
    now_ms: u64,
) -> bool {
    let previous = state.editor_ui.prototype.hover;
    let canvas = crate::widgets::host_canvas_geometry::canvas_rect(state, viewport.x, viewport.y);
    let status =
        crate::widgets::host_canvas_geometry::status_bar_rect(state, viewport.x, viewport.y);
    let next = if let Some(rect) = status.filter(|rect| rect.contains(point)) {
        crate::widgets::StatusBar::for_editor(state).connection_hint(rect, point)
    } else {
        hit(state, scene, canvas, point)
    }
    .map(|(center, label)| PrototypeHover {
        center: (center.x, center.y),
        label,
        since_ms: previous
            .filter(|hover| hover.label == label && hover.center == (center.x, center.y))
            .map_or(now_ms, |hover| hover.since_ms),
    });
    state.editor_ui.prototype.hover = next;
    previous != next
}

pub fn deadline(ui: &EditorUiState) -> Option<u64> {
    let hover = ui.prototype.hover?;
    eligible(ui).then(|| hover.since_ms.saturating_add(TOOLTIP_DWELL_MS))
}

pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    canvas: Rect,
    hovered: Option<PrototypeHover>,
    now_ms: u64,
) {
    let ui = &state.editor_ui;
    let Some(hover) = hovered.filter(|_| deadline(ui).is_some_and(|due| now_ms >= due)) else {
        return;
    };
    let anchor = square(Point2D::new(hover.center.0, hover.center.1), 13.);
    let side = if anchor.origin.y - TOOLTIP_HEIGHT - TOOLTIP_ANCHOR_GAP >= canvas.origin.y {
        TooltipPlacement::Above
    } else {
        TooltipPlacement::Below
    };
    paint_tooltip(
        cx,
        &theme_for(ui),
        anchor,
        translate(ui, hover.label),
        None,
        side,
        Some((canvas.origin.x + 4., canvas.origin.x + canvas.size.x - 4.)),
    );
}
