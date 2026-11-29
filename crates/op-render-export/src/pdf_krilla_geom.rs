//! Pure-Rust vector geometry and path builders for [`crate::pdf_krilla`].
//!
//! Translates layout-resolved [`SceneNode`] shapes — rectangles, uniform and
//! per-corner rounded rectangles, ellipses/arcs, regular polygons, lines,
//! Bezier anchor paths, polylines, and SVG `d` path strings — into `krilla`
//! vector [`Path`] values without touching Skia.

use krilla::geom::{Path, PathBuilder, Rect as KrillaRect, Transform};
use op_editor_ui::layout_scene::{regular_polygon_points, NodeKind, SceneNode};
use op_editor_ui::{Point2D, Rect};

/// Standard cubic Bezier approximation factor for a 90-degree circular arc:
/// `4 * (sqrt(2) - 1) / 3`.
const KAPPA: f32 = 0.552_284_8;

/// Returns a rectangle with non-negative width and height.
pub(crate) fn normalize_rect(r: Rect) -> Rect {
    let x0 = r.origin.x.min(r.origin.x + r.size.x);
    let y0 = r.origin.y.min(r.origin.y + r.size.y);
    Rect {
        origin: Point2D::new(x0, y0),
        size: Point2D::new(r.size.x.abs(), r.size.y.abs()),
    }
}

/// Computes the node's local flip + rotation affine transform around its
/// aggregate bounds centre, matching `svg_export::transform::node_transform`.
pub(crate) fn node_affine(node: &SceneNode) -> glam::Affine2 {
    if node.rotation == 0.0 && !node.flip_x && !node.flip_y {
        return glam::Affine2::IDENTITY;
    }
    let pivot_rect = node.aggregate_bounds();
    if pivot_rect.size.x == 0.0 && pivot_rect.size.y == 0.0 {
        return glam::Affine2::IDENTITY;
    }
    let pivot = glam::Vec2::new(
        pivot_rect.origin.x + pivot_rect.size.x * 0.5,
        pivot_rect.origin.y + pivot_rect.size.y * 0.5,
    );
    let around = |inner| {
        glam::Affine2::from_translation(pivot) * inner * glam::Affine2::from_translation(-pivot)
    };
    let flip = around(glam::Affine2::from_scale(glam::Vec2::new(
        if node.flip_x { -1.0 } else { 1.0 },
        if node.flip_y { -1.0 } else { 1.0 },
    )));
    let rotation = around(glam::Affine2::from_angle(node.rotation));
    flip * rotation
}

/// Converts a `glam::Affine2` into a `krilla::geom::Transform`.
pub(crate) fn affine_to_krilla(xform: glam::Affine2) -> Transform {
    let m = xform.matrix2;
    let t = xform.translation;
    Transform::from_row(m.x_axis.x, m.x_axis.y, m.y_axis.x, m.y_axis.y, t.x, t.y)
}

/// Resolves per-corner radii `[tl, tr, br, bl]` clamped to half the shorter side.
pub(crate) fn resolved_corner_radii(
    rect: Rect,
    corner_radius: f32,
    corner_radii: Option<[f32; 4]>,
) -> [f32; 4] {
    let max_r = (rect.size.x.min(rect.size.y) * 0.5).max(0.0);
    let raw = corner_radii.unwrap_or([corner_radius; 4]);
    [
        raw[0].clamp(0.0, max_r),
        raw[1].clamp(0.0, max_r),
        raw[2].clamp(0.0, max_r),
        raw[3].clamp(0.0, max_r),
    ]
}

/// Builds a rectangle or rounded-rectangle [`Path`] (supporting independent
/// per-corner radii `[tl, tr, br, bl]`).
pub(crate) fn rounded_rect_path(
    rect: Rect,
    corner_radius: f32,
    corner_radii: Option<[f32; 4]>,
) -> Option<Path> {
    let r = normalize_rect(rect);
    if r.size.x <= 0.0 || r.size.y <= 0.0 {
        return None;
    }
    let [tl, tr, br, bl] = resolved_corner_radii(r, corner_radius, corner_radii);
    if tl <= 0.0 && tr <= 0.0 && br <= 0.0 && bl <= 0.0 {
        let mut pb = PathBuilder::new();
        pb.push_rect(KrillaRect::from_xywh(
            r.origin.x, r.origin.y, r.size.x, r.size.y,
        )?);
        return pb.finish();
    }

    let x0 = r.origin.x;
    let y0 = r.origin.y;
    let x1 = r.origin.x + r.size.x;
    let y1 = r.origin.y + r.size.y;

    let mut pb = PathBuilder::new();
    pb.move_to(x0 + tl, y0);
    pb.line_to(x1 - tr, y0);
    if tr > 0.0 {
        let k = tr * KAPPA;
        pb.cubic_to(x1 - tr + k, y0, x1, y0 + tr - k, x1, y0 + tr);
    }
    pb.line_to(x1, y1 - br);
    if br > 0.0 {
        let k = br * KAPPA;
        pb.cubic_to(x1, y1 - br + k, x1 - br + k, y1, x1 - br, y1);
    }
    pb.line_to(x0 + bl, y1);
    if bl > 0.0 {
        let k = bl * KAPPA;
        pb.cubic_to(x0 + bl - k, y1, x0, y1 - bl + k, x0, y1 - bl);
    }
    pb.line_to(x0, y0 + tl);
    if tl > 0.0 {
        let k = tl * KAPPA;
        pb.cubic_to(x0, y0 + tl - k, x0 + tl - k, y0, x0 + tl, y0);
    }
    pb.close();
    pb.finish()
}

/// Builds an exact 4-cubic-Bezier oval (or arc/wedge/donut) [`Path`].
pub(crate) fn ellipse_path(
    rect: Rect,
    arc_start_deg: Option<f32>,
    arc_sweep_deg: Option<f32>,
    arc_inner_radius: Option<f32>,
) -> Option<Path> {
    let r = normalize_rect(rect);
    if r.size.x <= 0.0 || r.size.y <= 0.0 {
        return None;
    }
    let cx = r.origin.x + r.size.x * 0.5;
    let cy = r.origin.y + r.size.y * 0.5;
    let rx = r.size.x * 0.5;
    let ry = r.size.y * 0.5;

    let inner = arc_inner_radius.unwrap_or(0.0).clamp(0.0, 0.999);
    let sweep = arc_sweep_deg.unwrap_or(360.0);
    let is_full = arc_start_deg.is_none() && arc_sweep_deg.is_none() && inner <= 0.0;
    if is_full || (sweep.abs() >= 359.99 && inner <= 0.0) {
        return full_oval_path(cx, cy, rx, ry);
    }

    // Arc / wedge / donut fallback tessellated smoothly at <= 6 degrees/step.
    let start_rad = arc_start_deg.unwrap_or(0.0).to_radians();
    let sweep_rad = sweep.clamp(-360.0, 360.0).to_radians();
    if sweep_rad.abs() < 1e-4 {
        return None;
    }
    let steps = ((sweep.abs() / 6.0).ceil() as usize).max(8);
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = start_rad + sweep_rad * (i as f32 / steps as f32);
        let x = cx + rx * a.cos();
        let y = cy + ry * a.sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    if inner > 0.0 {
        let irx = rx * inner;
        let iry = ry * inner;
        for i in (0..=steps).rev() {
            let a = start_rad + sweep_rad * (i as f32 / steps as f32);
            pb.line_to(cx + irx * a.cos(), cy + iry * a.sin());
        }
        pb.close();
    } else if sweep.abs() < 359.99 {
        pb.line_to(cx, cy);
        pb.close();
    } else {
        pb.close();
    }
    pb.finish()
}

fn full_oval_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    let kx = rx * KAPPA;
    let ky = ry * KAPPA;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    pb.close();
    pb.finish()
}

/// Builds a closed regular polygon [`Path`] inscribed in `rect`.
pub(crate) fn polygon_path(rect: Rect, sides: u32) -> Option<Path> {
    let r = normalize_rect(rect);
    if r.size.x <= 0.0 || r.size.y <= 0.0 {
        return None;
    }
    let points = regular_polygon_points(r, sides);
    if points.len() < 3 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(points[0].x, points[0].y);
    for p in &points[1..] {
        pb.line_to(p.x, p.y);
    }
    pb.close();
    pb.finish()
}

/// Builds a line segment [`Path`] spanning `bounds.origin -> bounds.origin + bounds.size`.
pub(crate) fn line_path(bounds: Rect) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(bounds.origin.x, bounds.origin.y);
    pb.line_to(
        bounds.origin.x + bounds.size.x,
        bounds.origin.y + bounds.size.y,
    );
    pb.finish()
}

/// Parses an SVG `d` path string into a `krilla::geom::Path` fitted into
/// `bounds`, supporting all SVG path commands (including elliptical arcs `A/a`,
/// smooth cubics/quads, relative commands, and compound subpaths).
pub(crate) fn svg_d_path(d: &str, bounds: Rect) -> Option<Path> {
    let escaped = escape_xml_attr(d);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path d="{escaped}" fill="black"/></svg>"#
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let mut pb = PathBuilder::new();
    let mut has_segments = false;
    collect_usvg_group(tree.root(), &mut pb, &mut has_segments);
    if !has_segments {
        return None;
    }
    let raw = pb.finish()?;
    let fit = svg_path_fit_transform(d, bounds);
    raw.transform(fit)
}

fn collect_usvg_group(group: &usvg::Group, pb: &mut PathBuilder, has_segments: &mut bool) {
    for child in group.children() {
        match child {
            usvg::Node::Path(path) => {
                for seg in path.data().segments() {
                    *has_segments = true;
                    match seg {
                        usvg::tiny_skia_path::PathSegment::MoveTo(p) => pb.move_to(p.x, p.y),
                        usvg::tiny_skia_path::PathSegment::LineTo(p) => pb.line_to(p.x, p.y),
                        usvg::tiny_skia_path::PathSegment::QuadTo(p0, p1) => {
                            pb.quad_to(p0.x, p0.y, p1.x, p1.y);
                        }
                        usvg::tiny_skia_path::PathSegment::CubicTo(p0, p1, p2) => {
                            pb.cubic_to(p0.x, p0.y, p1.x, p1.y, p2.x, p2.y);
                        }
                        usvg::tiny_skia_path::PathSegment::Close => pb.close(),
                    }
                }
            }
            usvg::Node::Group(sub) => collect_usvg_group(sub, pb, has_segments),
            _ => {}
        }
    }
}

fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn svg_path_fit_transform(d: &str, bounds: Rect) -> Transform {
    let rect = normalize_rect(bounds);
    let Some((source_x, source_y, source_w, source_h)) = op_editor_core::svg_path_data_bounds(d)
    else {
        return Transform::from_translate(rect.origin.x, rect.origin.y);
    };
    let sx = if source_w.abs() > 0.01 {
        rect.size.x / source_w
    } else {
        1.0
    };
    let sy = if source_h.abs() > 0.01 {
        rect.size.y / source_h
    } else {
        1.0
    };
    let tx = rect.origin.x - source_x * sx;
    let ty = rect.origin.y - source_y * sy;
    Transform::from_row(sx, 0.0, 0.0, sy, tx, ty)
}

/// Builds a vector [`Path`] for a `NodeKind::Path` node from `svg_path`,
/// Bezier `path_anchors`, or polyline `points`.
pub(crate) fn path_node_path(node: &SceneNode) -> Option<Path> {
    if let Some(d) = node.svg_path.as_deref() {
        return svg_d_path(d, node.bounds);
    }
    if node.path_anchors.len() >= 2 {
        let anchors = &node.path_anchors;
        let mut pb = PathBuilder::new();
        pb.move_to(anchors[0].pos.x, anchors[0].pos.y);
        for pair in anchors.windows(2) {
            append_anchor_segment(&mut pb, &pair[0], &pair[1]);
        }
        if node.path_closed {
            append_anchor_segment(&mut pb, &anchors[anchors.len() - 1], &anchors[0]);
            pb.close();
        }
        return pb.finish();
    }
    if node.points.len() >= 2 {
        let mut pb = PathBuilder::new();
        pb.move_to(node.points[0].x, node.points[0].y);
        for p in &node.points[1..] {
            pb.line_to(p.x, p.y);
        }
        if node.path_closed {
            pb.close();
        }
        return pb.finish();
    }
    None
}

fn append_anchor_segment(
    pb: &mut PathBuilder,
    a: &op_editor_ui::layout_scene::SceneAnchor,
    b: &op_editor_ui::layout_scene::SceneAnchor,
) {
    let p0 = a.pos;
    let p3 = b.pos;
    let p1 = a.handle_out.unwrap_or(p0);
    let p2 = b.handle_in.unwrap_or(p3);
    if p1 == p0 && p2 == p3 {
        pb.line_to(p3.x, p3.y);
    } else {
        pb.cubic_to(p1.x, p1.y, p2.x, p2.y, p3.x, p3.y);
    }
}

/// Builds the primary geometric silhouette [`Path`] for any drawable [`SceneNode`].
pub(crate) fn shape_path_for_node(node: &SceneNode) -> Option<Path> {
    match &node.kind {
        NodeKind::Rect | NodeKind::Frame => {
            rounded_rect_path(node.bounds, node.corner_radius, node.corner_radii)
        }
        NodeKind::Ellipse => ellipse_path(
            node.bounds,
            node.arc_start_angle,
            node.arc_sweep_angle,
            node.arc_inner_radius,
        ),
        NodeKind::Polygon => polygon_path(node.bounds, node.polygon_sides),
        NodeKind::Line => line_path(node.bounds),
        NodeKind::Path => path_node_path(node),
        NodeKind::Other(_) => rounded_rect_path(node.bounds, node.corner_radius, node.corner_radii),
        NodeKind::Group | NodeKind::Text => None,
    }
}

/// Computes a rect adjusted for `Inside` / `Center` / `Outside` stroke alignment.
pub(crate) fn stroke_aligned_rect(
    rect: Rect,
    width: f32,
    align: op_editor_ui::layout_scene::SceneStrokeAlign,
) -> Rect {
    let r = normalize_rect(rect);
    let inset = match align {
        op_editor_ui::layout_scene::SceneStrokeAlign::Inside => width * 0.5,
        op_editor_ui::layout_scene::SceneStrokeAlign::Center => 0.0,
        op_editor_ui::layout_scene::SceneStrokeAlign::Outside => -width * 0.5,
    };
    Rect::xywh(
        r.origin.x + inset,
        r.origin.y + inset,
        (r.size.x - inset * 2.0).max(0.0),
        (r.size.y - inset * 2.0).max(0.0),
    )
}
