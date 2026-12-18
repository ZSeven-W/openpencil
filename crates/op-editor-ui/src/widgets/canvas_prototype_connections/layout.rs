use super::*;
use op_editor_core::prototype::{Anchor, ConnectionVisibility};

#[path = "diagnostics.rs"]
mod diagnostics;

pub struct Overlay<'a> {
    paths: Vec<(&'a Link, Curve)>,
}

pub(super) fn label_rect(link: &Link, point: Point2D, scale: f32) -> Rect {
    let LinkKind::Annotation { label, .. } = &link.kind else {
        return square(point, 0.);
    };
    let width = label
        .chars()
        .map(|character| if character.is_ascii() { 9. } else { 14. })
        .sum::<f32>()
        .min(172.)
        + 22.;
    let width = width * scale;
    Rect::xywh(
        point.x - width / 2.,
        point.y - 13. * scale,
        width,
        26. * scale,
    )
}

fn intersects(left: Rect, right: Rect) -> bool {
    left.origin.x < right.origin.x + right.size.x
        && right.origin.x < left.origin.x + left.size.x
        && left.origin.y < right.origin.y + right.size.y
        && right.origin.y < left.origin.y + left.size.y
}

#[derive(Clone, Copy)]
struct Port {
    point: Point2D,
    normal: Point2D,
}

impl Port {
    fn new(rect: Rect, side: Anchor, auto: Point2D) -> Self {
        let normal = match side {
            Anchor::Auto => auto,
            Anchor::Left => Point2D::new(-1., 0.),
            Anchor::Right => Point2D::new(1., 0.),
            Anchor::Top => Point2D::new(0., -1.),
            Anchor::Bottom => Point2D::new(0., 1.),
        };
        let mid = center(rect);
        Self {
            point: Point2D::new(
                mid.x + normal.x * rect.size.x * 0.5,
                mid.y + normal.y * rect.size.y * 0.5,
            ),
            normal,
        }
    }

    fn opposite(self) -> Point2D {
        Point2D::new(-self.normal.x, -self.normal.y)
    }
}

pub(super) fn nearest_side(rect: Rect, cursor: (f32, f32)) -> Anchor {
    let mid = center(rect);
    let horizontal = (cursor.0 - mid.x) / rect.size.x.max(1.);
    let vertical = (cursor.1 - mid.y) / rect.size.y.max(1.);
    if horizontal.abs().max(vertical.abs()) < 0.2 {
        Anchor::Auto
    } else if horizontal.abs() > vertical.abs() {
        if horizontal < 0. {
            Anchor::Left
        } else {
            Anchor::Right
        }
    } else if vertical < 0. {
        Anchor::Top
    } else {
        Anchor::Bottom
    }
}

pub(super) fn handles(link: &Link, path: &Curve) -> Vec<Point2D> {
    if !link.routing.via.is_empty() {
        return path.waypoints(link.routing.via.len());
    }
    if !link.annotation() {
        vec![path.middle]
    } else {
        vec![]
    }
}

impl Geometry<'_> {
    pub(super) fn adjust(
        &self,
        drag: &LinkDrag,
        link: &Link,
    ) -> Option<op_editor_core::prototype::Routing> {
        let (mode, start_x, start_y) = drag.adjustment?;
        let (left, top) = drag.cursor;
        let mut routing = link.routing.clone();
        match mode {
            Adjustment::Label => {
                if (left - drag.pressed_at.0).hypot(top - drag.pressed_at.1) < 3. {
                    return None;
                }
                let path = self.route(link)?;
                let midpoint = curve::at(&path.points, 0.5);
                let dx = left - start_x;
                let dy = top - start_y;
                let snapped = path.snap_fraction(Point2D::new(midpoint.x + dx, midpoint.y + dy));
                routing.label_position = snapped.filter(|fraction| *fraction != 0.5);
                routing.label_offset = snapped
                    .is_none()
                    .then_some([dx / self.zoom, dy / self.zoom]);
            }
            Adjustment::Source => {
                routing.source_anchor =
                    nearest_side(*self.rects.get(link.source.as_str())?, drag.cursor)
            }
            Adjustment::MoveWaypoint(index) | Adjustment::InsertWaypoint(index) => {
                if (left - start_x).hypot(top - start_y) < 3. {
                    return None;
                }
                let point = [
                    (left - self.origin.x) / self.zoom,
                    (top - self.origin.y) / self.zoom,
                ];
                if matches!(mode, Adjustment::MoveWaypoint(_)) {
                    *routing.via.get_mut(index)? = point;
                } else if routing.via.len() < 16 && index <= routing.via.len() {
                    routing.via.insert(index, point);
                } else {
                    return None;
                }
            }
        }
        routing.valid().then_some(routing)
    }
    fn route(&self, link: &Link) -> Option<Curve> {
        let source = *self.rects.get(link.source.as_str())?;
        let target = *self.rects.get(link.target.as_str())?;
        let original = Curve::between(source, target)?;
        let route = &link.routing;
        let automatic = route.source_anchor == Anchor::Auto && route.target_anchor == Anchor::Auto;
        if !link.annotation() && automatic && route.via.is_empty() {
            return Some(original);
        }
        let axis = original.axis;
        let mut from = Port::new(source, route.source_anchor, axis);
        let mut to = Port::new(target, route.target_anchor, Point2D::new(-axis.x, -axis.y));
        let mut via: Vec<_> = route
            .via
            .iter()
            .take(16)
            .map(|point| {
                Point2D::new(
                    self.origin.x + point[0] * self.zoom,
                    self.origin.y + point[1] * self.zoom,
                )
            })
            .collect();
        if link.annotation() && automatic {
            let span = if axis.x != 0. {
                source.size.y.min(target.size.y)
            } else {
                source.size.x.min(target.size.x)
            };
            let shift = (span * 0.5 - 16.).clamp(0., 16.);
            let offset = |point: Point2D, amount: f32| {
                Point2D::new(point.x + axis.y * amount, point.y - axis.x * amount)
            };
            from.point = offset(from.point, shift);
            to.point = offset(to.point, shift);
            if via.is_empty() {
                let gap = (to.point.x - from.point.x).hypot(to.point.y - from.point.y);
                via.push(offset(original.middle, shift + (gap * 0.08).min(16.)));
            }
        }
        via.insert(0, from.point);
        via.push(to.point);
        let mut curve = Curve::through(&via, from.normal, to.opposite());
        if link.annotation() {
            if let Some(position) = route.label_position {
                curve.middle = curve::at(&curve.points, position);
            } else if let Some([dx, dy]) = route.label_offset {
                curve.middle.x += dx * self.zoom;
                curve.middle.y += dy * self.zoom;
            }
        }
        Some(curve)
    }

    pub(super) fn paths<'link>(
        &self,
        links: &'link [Link],
        visible: ConnectionVisibility,
    ) -> Vec<(&'link Link, Curve)> {
        links
            .iter()
            .filter(|link| visible.shows(link.annotation()))
            .filter_map(|link| self.route(link).map(|curve| (link, curve)))
            .collect()
    }
}

impl<'a> Overlay<'a> {
    pub fn new(
        nodes: &[SceneNode],
        links: &'a [Link],
        visible: ConnectionVisibility,
        origin: Point2D,
        zoom: f32,
    ) -> Self {
        if links.is_empty() {
            return Self { paths: Vec::new() };
        }
        let mut geometry = Geometry::default();
        geometry.collect(nodes, None, origin, zoom);
        Self {
            paths: geometry.paths(links, visible),
        }
    }

    pub fn overlaps(&self) -> Vec<(String, String)> {
        let mut labels = Vec::new();
        let mut found = Vec::new();
        for (link, path) in &self.paths {
            if let LinkKind::Annotation { id, .. } = &link.kind {
                let rect = label_rect(link, path.middle, 1.);
                for (other, prior) in &labels {
                    if intersects(*prior, rect) {
                        found.push((String::from(*other), id.as_str().to_owned()));
                    }
                    if found.len() >= 100 {
                        return found;
                    }
                }
                labels.push((id.as_str(), rect));
            }
        }
        found
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.paths
            .iter()
            .flat_map(|(link, path)| {
                path.points
                    .iter()
                    .map(|point| square(*point, 10.))
                    .chain(link.annotation().then(|| label_rect(link, path.middle, 1.)))
            })
            .reduce(|first, second| {
                let left = first.origin.x.min(second.origin.x);
                let top = first.origin.y.min(second.origin.y);
                Rect::xywh(
                    left,
                    top,
                    (first.origin.x + first.size.x).max(second.origin.x + second.size.x) - left,
                    (first.origin.y + first.size.y).max(second.origin.y + second.size.y) - top,
                )
            })
    }

    pub fn paint(&mut self, cx: &mut PaintCx<'_>, origin: Point2D) {
        for (link, path) in &mut self.paths {
            for point in path
                .points
                .iter_mut()
                .chain([&mut path.middle, &mut path.end])
            {
                point.x += origin.x;
                point.y += origin.y;
            }
            let (color, style) = match &link.kind {
                LinkKind::Annotation { style, .. } => (NOTE, *style),
                _ => (
                    Color {
                        r: 0.23,
                        g: 0.51,
                        b: 0.96,
                        a: 1.,
                    },
                    FlowStyle {
                        dashed: false,
                        arrow: true,
                    },
                ),
            };
            path.paint(cx, color, style, false);
        }
        for (link, path) in &self.paths {
            if let LinkKind::Annotation { label, .. } = &link.kind {
                show_label(cx, path.middle, label, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::curve::at;
    use super::*;
    use op_editor_core::prototype::Routing;

    #[test]
    fn smooth_route_preserves_editable_knots_and_separates_return_ports() {
        let geometry = Geometry {
            zoom: 1.,
            rects: HashMap::from([
                ("item", Rect::xywh(20., 80., 200., 40.)),
                ("list", Rect::xywh(0., 0., 240., 400.)),
                ("detail", Rect::xywh(460., 0., 240., 400.)),
            ]),
            ..Default::default()
        };
        let note = |source: &str, target: &str| Link {
            source: NodeId::new(source),
            target: NodeId::new(target),
            routing: Routing::default(),
            kind: LinkKind::Annotation {
                id: NodeId::new(source),
                label: source.to_owned(),
                style: DEFAULT_NOTE,
            },
        };
        let links = [
            Link {
                source: NodeId::new("item"),
                target: NodeId::new("detail"),
                routing: Routing {
                    via: vec![[330., 74.], [412., 84.]],
                    source_anchor: Anchor::Right,
                    target_anchor: Anchor::Left,
                    ..Default::default()
                },
                kind: LinkKind::Jump {
                    trigger: "onTap".into(),
                    index: 0,
                    editable: true,
                },
            },
            note("list", "detail"),
            note("detail", "list"),
        ];
        let paths = geometry.paths(&links, ConnectionVisibility::ALL);
        let jump = &paths[0].1;
        let outward = &paths[1].1;
        let back = &paths[2].1;
        let single = geometry.paths(&links[1..2], ConnectionVisibility::ALL);
        assert_eq!(single[0].1.points, outward.points);
        assert_eq!(single[0].1.middle, outward.middle);
        let jump_only = geometry.paths(&links[..1], ConnectionVisibility::ALL);
        assert_eq!(jump_only[0].1.points, jump.points);
        assert_eq!(
            handles(&links[0], jump),
            [Point2D::new(330., 74.), Point2D::new(412., 84.)]
        );
        assert_eq!(jump.axis, Point2D::new(1., 0.));
        assert!(jump.points[1].y > 99.);
        assert!((jump.points[jump.points.len() - 2].y - jump.end.y).abs() < 1.);
        for (index, fraction) in [0.15, 0.51, 0.88].into_iter().enumerate() {
            let point = at(&jump.points, fraction);
            assert!(jump.hit(point));
            assert_eq!(jump.insertion_index(point), index);
        }
        assert!(outward.end.y < jump.end.y && jump.end.y < back.points[0].y);
        assert!(outward.points[0].y < back.end.y);
        assert_eq!(outward.points[0].y, outward.end.y);
        assert_eq!(back.points[0].y, back.end.y);
        assert!(outward.middle.y < outward.points[0].y && back.middle.y > back.points[0].y);
        assert!(!intersects(
            label_rect(&links[1], outward.middle, 1.),
            label_rect(&links[2], back.middle, 1.)
        ));
    }
}
