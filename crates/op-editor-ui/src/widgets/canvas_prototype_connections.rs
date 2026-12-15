use super::{CanvasNodeDragOverlay, CanvasViewport, PaintCx};
use crate::layout_scene::SceneNode;
use crate::{Color, Point2D, Rect};
use jian_ops_schema::node::PenNode;
use op_editor_core::interaction_edit::static_navigation_paths;
use op_editor_core::pen_node_ext::PenNodeExt;
use std::collections::{HashMap, HashSet};

fn connections(roots: &[PenNode]) -> Vec<(&str, &str)> {
    let mut screens = HashMap::new();
    for root in roots {
        if let Some(route) = root.screen().filter(|path| !path.is_empty()) {
            screens
                .entry(route)
                .and_modify(|target| *target = None)
                .or_insert(Some(root.id_str()));
        }
    }
    let mut links = Vec::new();
    if screens.is_empty() {
        return links;
    }
    let mut pending = Vec::new();
    for root in roots {
        pending.push(root);
        while let Some(node) = pending.pop() {
            if let Some(children) = node.children() {
                pending.extend(children);
            }
            let Some(events) = node.events() else {
                continue;
            };
            let mut seen = HashSet::new();
            for path in static_navigation_paths(events) {
                if let Some(&Some(target)) = screens.get(path.as_str()) {
                    if target != root.id_str() && seen.insert(target) {
                        links.push((node.id_str(), target));
                    }
                }
            }
        }
    }
    links
}

fn locate_endpoints(
    nodes: &[SceneNode],
    endpoints: &mut HashMap<&str, Option<Rect>>,
    drag: Option<&CanvasNodeDragOverlay>,
    offset: Point2D,
    zoom: f32,
) {
    for node in nodes.iter().filter(|node| !node.hidden) {
        let mut origin = offset;
        if let Some(active) = drag.filter(|active| active.node_id == node.id) {
            let current = node.aggregate_bounds().origin;
            origin.x += (active.target_origin_doc.x - current.x) * zoom;
            origin.y += (active.target_origin_doc.y - current.y) * zoom;
        }
        if let Some(endpoint) = endpoints.get_mut(node.id.as_str()) {
            let bounds = node.aggregate_bounds();
            *endpoint = Some(Rect::xywh(
                origin.x + bounds.origin.x * zoom,
                origin.y + bounds.origin.y * zoom,
                bounds.size.x * zoom,
                bounds.size.y * zoom,
            ));
        }
        if !node.children.is_empty() {
            locate_endpoints(node.visible_children(), endpoints, drag, origin, zoom);
        }
    }
}

fn arrow(cx: &mut PaintCx<'_>, source: Rect, target: Rect, color: Color) {
    let center = |rect: Rect| {
        Point2D::new(
            rect.origin.x + rect.size.x * 0.5,
            rect.origin.y + rect.size.y * 0.5,
        )
    };
    let start = center(source);
    let end = center(target);
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let distance = dx.hypot(dy);
    if !distance.is_finite() || distance < 1.0 {
        return;
    }
    let unit = Point2D::new(dx / distance, dy / distance);
    let edge = |rect: Rect| {
        let horizontal = rect.size.x / unit.x.abs().max(f32::EPSILON);
        let vertical = rect.size.y / unit.y.abs().max(f32::EPSILON);
        horizontal.min(vertical) * 0.5
    };
    let tail = edge(source);
    let tip = distance - edge(target);
    if tip - tail < 6.0 {
        return;
    }
    let point = |along: f32, across: f32| {
        Point2D::new(
            start.x + unit.x * along - unit.y * across,
            start.y + unit.y * along + unit.x * across,
        )
    };
    let from = point(tail, 0.0);
    let to = point(tip, 0.0);
    cx.backend.stroke_line(from, to, color, 2.0);
    cx.backend
        .fill_oval(Rect::xywh(from.x - 3.5, from.y - 3.5, 7.0, 7.0), color);
    for side in [-4.0, 4.0] {
        cx.backend
            .stroke_line(to, point(tip - 6.0, side), color, 2.0);
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    roots: &[PenNode],
    viewport: &CanvasViewport<'_>,
    canvas: Rect,
) {
    let Some(page) = viewport.scene.active_page() else {
        return;
    };
    let links = connections(roots);
    if links.is_empty() {
        return;
    }
    let mut endpoints = HashMap::new();
    for &(source, target) in &links {
        endpoints.insert(source, None);
        endpoints.insert(target, None);
    }
    locate_endpoints(
        &page.children,
        &mut endpoints,
        viewport.node_drag_overlay.as_ref(),
        viewport.viewport_origin(canvas),
        viewport.viewport.zoom,
    );
    cx.backend.save();
    cx.backend.clip_rect(canvas);
    for (source, target) in links {
        if let (Some(from), Some(to)) = (endpoints[source], endpoints[target]) {
            arrow(cx, from, to, viewport.theme.primary);
        }
    }
    cx.backend.restore();
}
