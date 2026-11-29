//! Pure-Rust 2D path boolean operations (Union / Subtract / Intersect / Exclude)
//! for the editor selection (Wave 4; zero Skia).
//!
//! Computes exact planar segment-subdivision boolean boundaries over closed
//! polylines (rects, rotated rects, ovals, regular polygons, pen paths, and
//! compound SVG `d` paths flattened via `jian_render::parse_svg_path_in_rect`).

use std::collections::HashMap;
use std::f64::consts::TAU;

use jian_render::{parse_svg_path_in_rect, PathSeg, RectF};
use op_editor_core::BooleanOp;
use op_editor_ui::layout_scene::{regular_polygon_points, LayoutScene, NodeKind, SceneNode};
use op_editor_ui::{Point2D, Rect};

/// Result of a boolean-op computation — source shape ids to remove plus
/// doc-space closed result contours (outer rings and holes).
pub struct BooleanResult {
    pub source_ids: Vec<String>,
    pub contours: Vec<Vec<(f64, f64)>>,
}

type Pt = (f64, f64);
type Shape = Vec<Vec<Pt>>;

/// Compute `op` over the selected boolean-compatible shape nodes.
pub fn compute_boolean_op(
    scene: &LayoutScene,
    selected: &[String],
    op: BooleanOp,
) -> Option<BooleanResult> {
    let page = scene.active_page()?;
    let mut source_ids = Vec::with_capacity(selected.len());
    let mut shapes = Vec::with_capacity(selected.len());
    for id in selected {
        let node = page.find(id)?;
        let shape = build_node_shape(node)?;
        source_ids.push(id.clone());
        shapes.push(shape);
    }
    if shapes.len() < 2 {
        return None;
    }

    let mut acc = shapes[0].clone();
    for rhs in &shapes[1..] {
        acc = eval_boolean(&acc, rhs, op);
        if acc.is_empty() {
            return None;
        }
    }
    if acc.is_empty() {
        return None;
    }
    Some(BooleanResult {
        source_ids,
        contours: acc,
    })
}

fn build_node_shape(node: &SceneNode) -> Option<Shape> {
    let shape = match node.kind {
        NodeKind::Frame | NodeKind::Rect => build_rect_shape(node.bounds),
        NodeKind::Ellipse => build_oval_shape(node.bounds),
        NodeKind::Polygon => {
            build_polyline_shape(&regular_polygon_points(node.bounds, node.polygon_sides))
        }
        NodeKind::Path => node
            .svg_path
            .as_deref()
            .and_then(|d| build_svg_shape(d, node.bounds))
            .or_else(|| build_polyline_shape(&node.points)),
        NodeKind::Line => {
            if node.points.len() >= 2 {
                build_polyline_shape(&node.points)
            } else {
                build_polyline_shape(&[
                    node.bounds.origin,
                    Point2D::new(
                        node.bounds.origin.x + node.bounds.size.x,
                        node.bounds.origin.y + node.bounds.size.y,
                    ),
                ])
            }
        }
        NodeKind::Group | NodeKind::Text | NodeKind::Other(_) => None,
    }?;
    Some(apply_node_rotation(shape, node))
}

fn build_rect_shape(bounds: Rect) -> Option<Shape> {
    if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
        return None;
    }
    let x0 = f64::from(bounds.origin.x);
    let y0 = f64::from(bounds.origin.y);
    let x1 = x0 + f64::from(bounds.size.x);
    let y1 = y0 + f64::from(bounds.size.y);
    Some(vec![vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]])
}

fn build_oval_shape(bounds: Rect) -> Option<Shape> {
    if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
        return None;
    }
    const SEGMENTS: usize = 64;
    let rx = f64::from(bounds.size.x) * 0.5;
    let ry = f64::from(bounds.size.y) * 0.5;
    let cx = f64::from(bounds.origin.x) + rx;
    let cy = f64::from(bounds.origin.y) + ry;
    let ring = (0..SEGMENTS)
        .map(|i| {
            let theta = TAU * (i as f64) / (SEGMENTS as f64);
            (cx + rx * theta.cos(), cy + ry * theta.sin())
        })
        .collect();
    Some(vec![ring])
}

fn build_polyline_shape(points: &[Point2D]) -> Option<Shape> {
    if points.len() < 3 {
        return None;
    }
    let ring: Vec<Pt> = points
        .iter()
        .map(|p| (f64::from(p.x), f64::from(p.y)))
        .collect();
    Some(vec![ring])
}

fn build_svg_shape(d: &str, bounds: Rect) -> Option<Shape> {
    let rect = RectF::new(
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.x,
        bounds.size.y,
    );
    let segs = parse_svg_path_in_rect(d, rect).ok()?;
    let mut contours: Shape = Vec::new();
    let mut current: Vec<Pt> = Vec::new();
    let mut cur = (0.0_f64, 0.0_f64);

    for seg in segs {
        match seg {
            PathSeg::MoveTo([x, y]) => {
                if current.len() >= 3 {
                    contours.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
                cur = (f64::from(x), f64::from(y));
                current.push(cur);
            }
            PathSeg::LineTo([x, y]) => {
                cur = (f64::from(x), f64::from(y));
                push_unique(&mut current, cur);
            }
            PathSeg::QuadTo([cx, cy], [x, y]) => {
                let p0 = cur;
                let p1 = (f64::from(cx), f64::from(cy));
                let p2 = (f64::from(x), f64::from(y));
                for step in 1..=12 {
                    let t = (step as f64) / 12.0;
                    let mt = 1.0 - t;
                    let pt = (
                        mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0,
                        mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1,
                    );
                    push_unique(&mut current, pt);
                }
                cur = p2;
            }
            PathSeg::CubicTo([c1x, c1y], [c2x, c2y], [x, y]) => {
                let p0 = cur;
                let p1 = (f64::from(c1x), f64::from(c1y));
                let p2 = (f64::from(c2x), f64::from(c2y));
                let p3 = (f64::from(x), f64::from(y));
                for step in 1..=16 {
                    let t = (step as f64) / 16.0;
                    let mt = 1.0 - t;
                    let pt = (
                        mt * mt * mt * p0.0
                            + 3.0 * mt * mt * t * p1.0
                            + 3.0 * mt * t * t * p2.0
                            + t * t * t * p3.0,
                        mt * mt * mt * p0.1
                            + 3.0 * mt * mt * t * p1.1
                            + 3.0 * mt * t * t * p2.1
                            + t * t * t * p3.1,
                    );
                    push_unique(&mut current, pt);
                }
                cur = p3;
            }
            PathSeg::Close => {
                if current.len() >= 3 {
                    contours.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
            }
        }
    }
    if current.len() >= 3 {
        contours.push(current);
    }
    (!contours.is_empty()).then_some(contours)
}

fn apply_node_rotation(mut shape: Shape, node: &SceneNode) -> Shape {
    if node.rotation.abs() <= f32::EPSILON {
        return shape;
    }
    let b = node.aggregate_bounds();
    let cx = f64::from(b.origin.x + b.size.x * 0.5);
    let cy = f64::from(b.origin.y + b.size.y * 0.5);
    let (s, c) = f64::from(node.rotation).sin_cos();
    for contour in &mut shape {
        for p in contour {
            let dx = p.0 - cx;
            let dy = p.1 - cy;
            *p = (cx + dx * c - dy * s, cy + dx * s + dy * c);
        }
    }
    shape
}

fn eval_boolean(a: &Shape, b: &Shape, op: BooleanOp) -> Shape {
    let mut raw_edges: Vec<(Pt, Pt)> = Vec::new();
    collect_edges(a, &mut raw_edges);
    collect_edges(b, &mut raw_edges);
    if raw_edges.is_empty() {
        return Vec::new();
    }

    // Split every segment at all intersections with other segments.
    let mut split_params: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; raw_edges.len()];
    for i in 0..raw_edges.len() {
        let (a0, a1) = raw_edges[i];
        for j in (i + 1)..raw_edges.len() {
            let (b0, b1) = raw_edges[j];
            for (ta, tb) in segment_intersections(a0, a1, b0, b1) {
                if ta > 1e-7 && ta < 1.0 - 1e-7 {
                    split_params[i].push(ta);
                }
                if tb > 1e-7 && tb < 1.0 - 1e-7 {
                    split_params[j].push(tb);
                }
            }
        }
    }

    let mut directed_edges: Vec<(Pt, Pt)> = Vec::new();
    let mut seen = std::collections::HashSet::<(i64, i64, i64, i64)>::new();

    for (idx, (p0, p1)) in raw_edges.iter().copied().enumerate() {
        let ts = &mut split_params[idx];
        ts.sort_by(|x, y| x.total_cmp(y));
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);

        for pair in ts.windows(2) {
            let u = lerp(p0, p1, pair[0]);
            let v = lerp(p0, p1, pair[1]);
            let dx = v.0 - u.0;
            let dy = v.1 - u.1;
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-5 {
                continue;
            }
            let mid = ((u.0 + v.0) * 0.5, (u.1 + v.1) * 0.5);
            let eps = (len * 1e-3).clamp(1e-4, 1e-2);
            let nx = -dy / len;
            let ny = dx / len;
            let left_pt = (mid.0 + nx * eps, mid.1 + ny * eps);
            let right_pt = (mid.0 - nx * eps, mid.1 - ny * eps);

            let left_in = eval_op(point_in_shape(left_pt, a), point_in_shape(left_pt, b), op);
            let right_in = eval_op(point_in_shape(right_pt, a), point_in_shape(right_pt, b), op);
            if left_in == right_in {
                continue;
            }
            let (from, to) = if left_in { (u, v) } else { (v, u) };
            let key = edge_key(from, to);
            if seen.insert(key) {
                directed_edges.push((from, to));
            }
        }
    }

    chain_edges_into_contours(&directed_edges)
}

fn eval_op(in_a: bool, in_b: bool, op: BooleanOp) -> bool {
    match op {
        BooleanOp::Union => in_a || in_b,
        BooleanOp::Subtract => in_a && !in_b,
        BooleanOp::Intersect => in_a && in_b,
        BooleanOp::Exclude => in_a ^ in_b,
    }
}

fn collect_edges(shape: &Shape, out: &mut Vec<(Pt, Pt)>) {
    for ring in shape {
        if ring.len() < 3 {
            continue;
        }
        for i in 0..ring.len() {
            let a = ring[i];
            let b = ring[(i + 1) % ring.len()];
            if dist_sq(a, b) > 1e-10 {
                out.push((a, b));
            }
        }
    }
}

fn point_in_shape(p: Pt, shape: &Shape) -> bool {
    let mut inside = false;
    for ring in shape {
        let n = ring.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            let crosses = (a.1 > p.1) != (b.1 > p.1);
            if crosses {
                let x_hit = a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1);
                if p.0 < x_hit {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

fn segment_intersections(a0: Pt, a1: Pt, b0: Pt, b1: Pt) -> Vec<(f64, f64)> {
    let r = (a1.0 - a0.0, a1.1 - a0.1);
    let s = (b1.0 - b0.0, b1.1 - b0.1);
    let denom = cross(r, s);
    let qp = (b0.0 - a0.0, b0.1 - a0.1);

    if denom.abs() > 1e-9 {
        let t = cross(qp, s) / denom;
        let u = cross(qp, r) / denom;
        if (-1e-7..=1.0 + 1e-7).contains(&t) && (-1e-7..=1.0 + 1e-7).contains(&u) {
            return vec![(t.clamp(0.0, 1.0), u.clamp(0.0, 1.0))];
        }
        return Vec::new();
    }

    // Collinear overlap: project each endpoint onto the opposite segment.
    let r_len2 = r.0 * r.0 + r.1 * r.1;
    let s_len2 = s.0 * s.0 + s.1 * s.1;
    if r_len2 < 1e-12 || s_len2 < 1e-12 {
        return Vec::new();
    }
    if cross(qp, r).abs() / r_len2.sqrt() > 1e-5 {
        return Vec::new();
    }

    let mut out = Vec::new();
    for (pt, tb) in [(b0, 0.0), (b1, 1.0)] {
        let ta = ((pt.0 - a0.0) * r.0 + (pt.1 - a0.1) * r.1) / r_len2;
        if (-1e-7..=1.0 + 1e-7).contains(&ta) {
            out.push((ta.clamp(0.0, 1.0), tb));
        }
    }
    for (pt, ta) in [(a0, 0.0), (a1, 1.0)] {
        let tb = ((pt.0 - b0.0) * s.0 + (pt.1 - b0.1) * s.1) / s_len2;
        if (-1e-7..=1.0 + 1e-7).contains(&tb) {
            out.push((ta, tb.clamp(0.0, 1.0)));
        }
    }
    out
}

fn chain_edges_into_contours(edges: &[(Pt, Pt)]) -> Shape {
    let mut adjacency: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (idx, (from, _)) in edges.iter().enumerate() {
        adjacency.entry(quantize(*from)).or_default().push(idx);
    }

    let mut used = vec![false; edges.len()];
    let mut contours: Shape = Vec::new();

    for start_idx in 0..edges.len() {
        if used[start_idx] {
            continue;
        }
        let mut loop_pts: Vec<Pt> = Vec::new();
        let start_key = quantize(edges[start_idx].0);
        let mut cur_idx = start_idx;

        loop {
            used[cur_idx] = true;
            let (from, to) = edges[cur_idx];
            push_simplified(&mut loop_pts, from);
            let next_key = quantize(to);
            if next_key == start_key {
                break;
            }
            let back_angle = (from.1 - to.1).atan2(from.0 - to.0);
            let next_edge = adjacency.get(&next_key).and_then(|list| {
                list.iter().copied().filter(|&i| !used[i]).max_by(|&a, &b| {
                    let (_, ta) = edges[a];
                    let (_, tb) = edges[b];
                    let da = ((ta.1 - to.1).atan2(ta.0 - to.0) - back_angle)
                        .rem_euclid(std::f64::consts::TAU);
                    let db = ((tb.1 - to.1).atan2(tb.0 - to.0) - back_angle)
                        .rem_euclid(std::f64::consts::TAU);
                    da.total_cmp(&db)
                })
            });
            match next_edge {
                Some(idx) => cur_idx = idx,
                None => {
                    push_simplified(&mut loop_pts, to);
                    break;
                }
            }
        }

        simplify_closing_vertex(&mut loop_pts);
        if loop_pts.len() >= 3 {
            contours.push(loop_pts);
        }
    }
    contours
}

fn push_unique(poly: &mut Vec<Pt>, p: Pt) {
    if poly.last().is_none_or(|last| dist_sq(*last, p) > 1e-10) {
        poly.push(p);
    }
}

fn push_simplified(poly: &mut Vec<Pt>, p: Pt) {
    const EPS_DIST: f64 = 0.05;
    if poly.last().is_some_and(|last| dist_sq(*last, p) < 1e-8) {
        return;
    }
    let n = poly.len();
    if n >= 2 {
        let a = poly[n - 2];
        let b = poly[n - 1];
        let dx = p.0 - a.0;
        let dy = p.1 - a.1;
        let seg = (dx * dx + dy * dy).sqrt();
        if seg > 1e-6 {
            let dist = ((b.0 - a.0) * dy - (b.1 - a.1) * dx).abs() / seg;
            if dist < EPS_DIST {
                poly[n - 1] = p;
                return;
            }
        }
    }
    poly.push(p);
}

fn simplify_closing_vertex(poly: &mut Vec<Pt>) {
    if poly.len() > 3 && dist_sq(poly[0], *poly.last().unwrap()) < 1e-6 {
        poly.pop();
    }
}

fn quantize(p: Pt) -> (i64, i64) {
    (
        (p.0 * 10_000.0).round() as i64,
        (p.1 * 10_000.0).round() as i64,
    )
}

fn edge_key(a: Pt, b: Pt) -> (i64, i64, i64, i64) {
    let qa = quantize(a);
    let qb = quantize(b);
    (qa.0, qa.1, qb.0, qb.1)
}

fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn dist_sq(a: Pt, b: Pt) -> f64 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_ui::layout_scene::{LayoutScene, SceneNode, ScenePage};
    use op_editor_ui::Rect;

    fn scene_with_two_squares() -> LayoutScene {
        let mut a = SceneNode::leaf("n10", NodeKind::Path);
        a.points = vec![
            Point2D::new(0.0, 0.0),
            Point2D::new(20.0, 0.0),
            Point2D::new(20.0, 20.0),
            Point2D::new(0.0, 20.0),
        ];
        a.bounds = Rect::xywh(0.0, 0.0, 20.0, 20.0);
        let mut b = SceneNode::leaf("n11", NodeKind::Path);
        b.points = vec![
            Point2D::new(10.0, 10.0),
            Point2D::new(30.0, 10.0),
            Point2D::new(30.0, 30.0),
            Point2D::new(10.0, 30.0),
        ];
        b.bounds = Rect::xywh(10.0, 10.0, 20.0, 20.0);
        LayoutScene {
            pages: vec![ScenePage {
                id: "p".into(),
                name: "P".into(),
                children: vec![a, b],
            }],
            active_page_index: 0,
        }
    }

    fn scene_with_two_rectangles() -> LayoutScene {
        let mut a = SceneNode::leaf("n10", NodeKind::Rect);
        a.bounds = Rect::xywh(0.0, 0.0, 20.0, 20.0);
        let mut b = SceneNode::leaf("n11", NodeKind::Rect);
        b.bounds = Rect::xywh(10.0, 0.0, 20.0, 20.0);
        LayoutScene {
            pages: vec![ScenePage {
                id: "p".into(),
                name: "P".into(),
                children: vec![a, b],
            }],
            active_page_index: 0,
        }
    }

    #[test]
    fn union_of_two_overlapping_squares_yields_a_polyline() {
        let scene = scene_with_two_squares();
        let sel = vec!["n10".to_string(), "n11".to_string()];
        let r = compute_boolean_op(&scene, &sel, BooleanOp::Union).expect("union computes");
        assert_eq!(r.source_ids.len(), 2);
        assert!(!r.contours.is_empty(), "union must yield a contour");
        assert!(r.contours[0].len() >= 4, "union outline needs >= 4 points");
    }

    #[test]
    fn intersect_keeps_overlap_region() {
        let scene = scene_with_two_squares();
        let sel = vec!["n10".to_string(), "n11".to_string()];
        let r = compute_boolean_op(&scene, &sel, BooleanOp::Intersect).expect("intersect computes");
        let xs = || r.contours.iter().flatten().map(|p| p.0);
        let min_x = xs().fold(f64::INFINITY, f64::min);
        let max_x = xs().fold(f64::NEG_INFINITY, f64::max);
        assert!((max_x - min_x - 10.0).abs() < 0.5);
    }

    #[test]
    fn subtract_accepts_two_rectangles() {
        let scene = scene_with_two_rectangles();
        let sel = vec!["n10".to_string(), "n11".to_string()];
        let r = compute_boolean_op(&scene, &sel, BooleanOp::Subtract).expect("subtract computes");
        assert_eq!(r.source_ids, sel);
        assert!(!r.contours.is_empty(), "subtract must yield a contour");
        let xs = || r.contours.iter().flatten().map(|p| p.0);
        let min_x = xs().fold(f64::INFINITY, f64::min);
        let max_x = xs().fold(f64::NEG_INFINITY, f64::max);
        assert!((min_x - 0.0).abs() < 0.5);
        assert!((max_x - 10.0).abs() < 0.5);
    }

    #[test]
    fn exclude_of_overlapping_squares_yields_two_disjoint_contours() {
        let scene = scene_with_two_squares();
        let sel = vec!["n10".to_string(), "n11".to_string()];
        let r = compute_boolean_op(&scene, &sel, BooleanOp::Exclude).expect("exclude computes");
        assert!(
            r.contours.len() >= 2,
            "XOR of overlapping squares splits into 2 regions"
        );
    }

    #[test]
    fn boolean_op_requires_two_path_nodes() {
        let scene = scene_with_two_squares();
        let sel = vec!["n10".to_string()];
        assert!(compute_boolean_op(&scene, &sel, BooleanOp::Union).is_none());
    }

    #[test]
    fn boolean_op_rejects_unsupported_nodes_in_selection() {
        let mut scene = scene_with_two_squares();
        let mut text = SceneNode::leaf("n12", NodeKind::Text);
        text.bounds = Rect::xywh(0.0, 0.0, 10.0, 10.0);
        scene.pages[0].children.push(text);
        let sel = vec!["n10".to_string(), "n11".to_string(), "n12".to_string()];
        assert!(compute_boolean_op(&scene, &sel, BooleanOp::Union).is_none());
    }

    #[test]
    fn boolean_op_accepts_svg_path_only_nodes() {
        let mut a = SceneNode::leaf("n10", NodeKind::Path);
        a.svg_path = Some("M 0 0 L 20 0 L 20 20 L 0 20 Z".into());
        a.bounds = Rect::xywh(0.0, 0.0, 20.0, 20.0);
        let mut b = SceneNode::leaf("n11", NodeKind::Path);
        b.svg_path = Some("M 0 0 L 20 0 L 20 20 L 0 20 Z".into());
        b.bounds = Rect::xywh(10.0, 10.0, 20.0, 20.0);
        let scene = LayoutScene {
            pages: vec![ScenePage {
                id: "p".into(),
                name: "P".into(),
                children: vec![a, b],
            }],
            active_page_index: 0,
        };
        let sel = vec!["n10".to_string(), "n11".to_string()];
        let r = compute_boolean_op(&scene, &sel, BooleanOp::Union)
            .expect("union of two svg-path-only nodes computes");
        assert!(!r.contours.is_empty());
    }
}
