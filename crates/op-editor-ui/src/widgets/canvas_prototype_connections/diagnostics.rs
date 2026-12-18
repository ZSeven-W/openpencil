use super::*;
use crate::layout_scene::NodeKind;
use jian_ops_schema::node::PenNode;
use serde_json::{json, Value};
use std::collections::HashSet;

fn segment_hits(pair: &[Point2D], rect: Rect) -> bool {
    let mut near = 0.0_f32;
    let mut far = 1.0_f32;
    for (start, end, low, size) in [
        (pair[0].x, pair[1].x, rect.origin.x, rect.size.x),
        (pair[0].y, pair[1].y, rect.origin.y, rect.size.y),
    ] {
        if start == end {
            if start <= low || start >= low + size {
                return false;
            }
            continue;
        }
        let first = (low - start) / (end - start);
        let last = (low + size - start) / (end - start);
        near = near.max(first.min(last));
        far = far.min(first.max(last));
    }
    near < far
}

fn crosses(first: &Curve, second: &Curve) -> bool {
    let side = |pair: &[Point2D], point: Point2D| {
        (pair[1].x - pair[0].x) * (point.y - pair[0].y)
            - (pair[1].y - pair[0].y) * (point.x - pair[0].x)
    };
    first.points.windows(2).any(|left| {
        second.points.windows(2).any(|right| {
            let start = side(left, right[0]);
            let end = side(left, right[1]);
            if start == end || start * end > 0. || side(right, left[0]) * side(right, left[1]) > 0.
            {
                return false;
            }
            let ratio = start / (start - end);
            let point = Point2D::new(
                right[0].x + ratio * (right[1].x - right[0].x),
                right[0].y + ratio * (right[1].y - right[0].y),
            );
            [first.points[0], first.end, second.points[0], second.end]
                .iter()
                .all(|tip| !square(*tip, 4.).contains(point))
        })
    })
}

fn reference(link: &Link) -> Value {
    match &link.kind {
        LinkKind::Annotation { id, .. } => json!({"annotationId":id.as_str()}),
        LinkKind::Jump { trigger, index, .. } => {
            json!({"sourceId":link.source.as_str(),"targetId":link.target.as_str(),"trigger":trigger,"index":index})
        }
    }
}

impl Overlay<'_> {
    pub fn visual_warnings(&self, nodes: &[SceneNode], roots: &[PenNode], zoom: f32) -> Vec<Value> {
        let mut warnings: Vec<_> = self.overlaps().into_iter().map(|(first,second)|json!({"code":"label_overlap","annotationIds":[first,second],"zoom":zoom})).collect();
        let mut buttons = HashSet::new();
        let mut pending: Vec<_> = roots.iter().collect();
        while let Some(node) = pending.pop() {
            if node.on_tap().is_some_and(|actions| !actions.is_empty()) {
                buttons.insert(node.id_str());
            }
            if let Some(children) = node.children() {
                pending.extend(children);
            }
        }
        let mut obstacles = Vec::new();
        let mut owners = HashMap::new();
        for root in nodes.iter().filter(|root| !root.hidden) {
            let mut pending = vec![root];
            while let Some(node) = pending.pop() {
                if node.hidden {
                    continue;
                }
                owners.insert(node.id.as_str(), root.id.as_str());
                pending.extend(node.visible_children());
                let kind = if node.id == root.id && node.kind == NodeKind::Frame {
                    "board"
                } else if node.kind == NodeKind::Text {
                    "text"
                } else if buttons.contains(node.id.as_str()) {
                    "button"
                } else {
                    continue;
                };
                let bounds = node.bounds;
                obstacles.push((
                    node.id.as_str(),
                    kind,
                    Rect::xywh(
                        bounds.origin.x * zoom,
                        bounds.origin.y * zoom,
                        bounds.size.x * zoom,
                        bounds.size.y * zoom,
                    ),
                ));
            }
        }
        for (index, (link, path)) in self.paths.iter().enumerate() {
            let label = link.annotation().then(|| label_rect(link, path.middle, 1.));
            let endpoints = [link.source.as_str(), link.target.as_str()];
            for &(id, kind, rect) in &obstacles {
                if warnings.len() >= 100 {
                    return warnings;
                }
                let attached = endpoints.contains(&id)
                    || (kind == "board"
                        && endpoints.iter().any(|key| owners.get(key) == Some(&id)));
                let code = if label.is_some_and(|area| intersects(area, rect)) {
                    "label_obstruction"
                } else if !attached && path.points.windows(2).any(|pair| segment_hits(pair, rect)) {
                    if kind == "board" {
                        "board_crossing"
                    } else {
                        "content_obstruction"
                    }
                } else {
                    continue;
                };
                warnings.push(
                    json!({"code":code,"link":reference(link),"nodeId":id,"kind":kind,"zoom":zoom}),
                );
            }
            for (other, prior) in &self.paths[..index] {
                if warnings.len() >= 100 {
                    return warnings;
                }
                let code = if label.is_some_and(|area| {
                    prior.points.windows(2).any(|pair| segment_hits(pair, area))
                }) || (other.annotation()
                    && path
                        .points
                        .windows(2)
                        .any(|pair| segment_hits(pair, label_rect(other, prior.middle, 1.))))
                {
                    "label_on_path"
                } else if square(path.end, 10.).contains(prior.end) {
                    "close_endpoints"
                } else if crosses(path, prior) {
                    "path_crossing"
                } else {
                    continue;
                };
                warnings.push(
                    json!({"code":code,"links":[reference(link),reference(other)],"zoom":zoom}),
                );
            }
        }
        warnings
    }
}
