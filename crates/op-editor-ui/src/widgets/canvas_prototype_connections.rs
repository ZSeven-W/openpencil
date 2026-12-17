use super::{draw_icon, text_metrics, CanvasNodeDragOverlay, CanvasViewport, Icon, PaintCx};
use crate::layout_scene::{LayoutScene, SceneNode};
use crate::{Color, Point2D, Rect, TextLayout};
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::prototype::{connections, screens, FlowStyle, Link, LinkDrag, LinkKind};
use op_editor_core::{EditorState, LayerContextTarget, NodeId, Tool};
use std::collections::HashMap;
mod curve;
pub mod tooltip;
use curve::{center, Curve};

pub(super) const NOTE: Color = Color {
    r: 0.98,
    g: 0.59,
    b: 0.16,
    a: 1.,
};
const DEFAULT_NOTE: FlowStyle = FlowStyle {
    dashed: true,
    arrow: true,
};

fn square(point: Point2D, radius: f32) -> Rect {
    Rect::xywh(point.x - radius, point.y - radius, 2. * radius, 2. * radius)
}

#[derive(Default)]
struct Geometry<'a> {
    rects: HashMap<&'a str, Rect>,
    order: Vec<&'a str>,
}

impl<'a> Geometry<'a> {
    fn new(view: &CanvasViewport<'a>, canvas: Rect) -> Self {
        let mut result = Self::default();
        if let Some(page) = view.scene.active_page() {
            result.collect(
                &page.children,
                view.node_drag_overlay.as_ref(),
                view.viewport_origin(canvas),
                view.viewport.zoom,
            );
        }
        result
    }

    fn collect(
        &mut self,
        nodes: &'a [SceneNode],
        drag: Option<&CanvasNodeDragOverlay>,
        offset: Point2D,
        zoom: f32,
    ) {
        for node in nodes.iter().filter(|node| !node.hidden) {
            let bounds = node.aggregate_bounds();
            let mut origin = offset;
            if let Some(active) = drag.filter(|active| active.node_id == node.id) {
                origin.x += (active.target_origin_doc.x - bounds.origin.x) * zoom;
                origin.y += (active.target_origin_doc.y - bounds.origin.y) * zoom;
            }
            self.rects.insert(
                &node.id,
                Rect::xywh(
                    origin.x + bounds.origin.x * zoom,
                    origin.y + bounds.origin.y * zoom,
                    bounds.size.x * zoom,
                    bounds.size.y * zoom,
                ),
            );
            self.order.push(&node.id);
            self.collect(node.visible_children(), drag, origin, zoom);
        }
    }

    fn path(&self, link: &Link) -> Option<Curve> {
        Curve::between(
            *self.rects.get(link.source.as_str())?,
            *self.rects.get(link.target.as_str())?,
        )
    }

    fn handles(&self, state: &EditorState) -> Option<impl Iterator<Item = (Point2D, bool)>> {
        let source = &state.selection.anchor;
        if state.selection_count() != 1
            || !state.is_editable(source)
            || state.ui.text_editing.is_some()
        {
            return None;
        }
        let rect = self.rects.get(source.as_str())?;
        let left = rect.origin.x + rect.size.x + 20.;
        let middle = center(*rect).y;
        let visibility = state.editor_ui.connection_visibility();
        Some(
            [
                (Point2D::new(left, middle - 13.), false),
                (Point2D::new(left, middle + 13.), true),
            ]
            .into_iter()
            .filter(move |(_, note)| visibility.shows(*note)),
        )
    }

    fn destination(&self, state: &EditorState, drag: &LinkDrag) -> Option<NodeId> {
        let point = Point2D::new(drag.cursor.0, drag.cursor.1);
        let (left, top, width, height) = drag.canvas;
        if !Rect::xywh(left, top, width, height).contains(point) {
            return None;
        }
        let source = self.rects.get(drag.source.as_str())?;
        let eligible = |id: &str| {
            self.rects.get(id).is_some_and(|rect| {
                rect.contains(point) && Curve::between(*source, *rect).is_some()
            })
        };
        if drag.annotation {
            self.order
                .iter()
                .rev()
                .find(|id| eligible(id))
                .and_then(|id| NodeId::new_opt(*id))
        } else {
            let roots = state.active_children();
            let routes = screens(roots);
            roots
                .iter()
                .find(|root| {
                    eligible(root.id_str())
                        && root
                            .screen()
                            .is_some_and(|path| routes.get(path) == Some(&Some(root.id_str())))
                        && !op_editor_core::walkers::descendant_contains(root, &drag.source)
                })
                .map(|root| NodeId::new(root.id_str()))
        }
    }
}

fn tools(link: &Link, path: &Curve) -> Vec<(Point2D, Icon)> {
    let icons = if link.annotation() {
        vec![Icon::Pencil, Icon::Minus, Icon::ArrowRight, Icon::Trash]
    } else {
        vec![Icon::Trash]
    };
    let start = path.middle.x - 14. * (icons.len() - 1) as f32;
    icons
        .into_iter()
        .enumerate()
        .map(|(index, icon)| {
            (
                Point2D::new(start + index as f32 * 28., path.middle.y - 32.),
                icon,
            )
        })
        .collect()
}

fn show_label(cx: &mut PaintCx<'_>, point: Point2D, text: &str, editing: bool) {
    let value = crate::util::ellipsize_to_width(text, 172., |part| {
        text_metrics::measure_chrome(cx.backend, part, 13.)
    });
    let width = text_metrics::measure_chrome(cx.backend, &value, 13.);
    let rect = Rect::xywh(point.x - width * 0.5 - 10., point.y - 12., width + 20., 24.);
    let ink = Color {
        r: 0.16,
        g: 0.10,
        b: 0.04,
        a: 1.,
    };
    cx.backend
        .fill_round_rect(rect, 12., if editing { Color::WHITE } else { NOTE });
    let run = TextLayout::single_run(
        &value,
        "system-ui",
        13.,
        ink.to_jian(),
        Point2D::new(0., 0.),
    );
    cx.backend
        .draw_text(&run, Point2D::new(rect.origin.x + 10., point.y + 4.5));
}

fn enabled(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    ui.prototype_connections_visible()
        && ui.can_edit_prototype_connections()
        && !ui.preview.mode
        && !ui.workspace.visible
        && !ui.works_reader_visible()
        && matches!(state.tool, Tool::Select)
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    view: &CanvasViewport<'_>,
    canvas: Rect,
) {
    let geometry = Geometry::new(view, canvas);
    let theme = view.theme;
    let ui = &state.editor_ui.prototype;
    let editable = enabled(state);
    let links = connections(state.active_children());
    cx.backend.save();
    cx.backend.clip_rect(canvas);
    let mut labels = Vec::new();
    let mut controls = Vec::new();
    for link in &links {
        if !state
            .editor_ui
            .connection_visibility()
            .shows(link.annotation())
        {
            continue;
        }
        let Some(path) = geometry.path(link) else {
            continue;
        };
        if editable && ui.drag.as_ref().and_then(|drag| drag.original.as_ref()) == Some(link) {
            continue;
        }
        let selected = editable && state.selection.is_empty() && ui.selected.as_ref() == Some(link);
        let (color, style) = match &link.kind {
            LinkKind::Jump { .. } => (
                theme.primary,
                FlowStyle {
                    dashed: false,
                    arrow: true,
                },
            ),
            LinkKind::Annotation { id, label, style } => {
                let draft = state.ui.layer_rename.as_ref().filter(|draft| {
                    editable && draft.target == LayerContextTarget::Layer(id.clone())
                });
                let title = draft
                    .map(|draft| format!("{}│", draft.input.text()))
                    .unwrap_or_else(|| label.clone());
                labels.push((path.middle, title, draft.is_some()));
                (NOTE, *style)
            }
        };
        path.paint(cx, color, style, selected);
        if selected && link.editable() {
            controls = tools(link, &path);
        }
    }
    for (point, text, editing) in labels {
        show_label(cx, point, &text, editing);
    }
    let mut hovered = None;
    for (point, icon) in controls {
        let active = ui.hover.filter(|hit| hit.center == (point.x, point.y));
        hovered = hovered.or(active);
        let fill = if active.is_some() {
            theme.button_hover
        } else {
            theme.popover
        };
        cx.backend.fill_round_rect(square(point, 13.), 6., fill);
        let ink = if icon == Icon::Trash {
            theme.destructive
        } else {
            theme.foreground
        };
        draw_icon(cx.backend, icon, square(point, 7.).origin, 14., ink, 1.6);
    }
    if editable {
        if let Some(drag) = &ui.drag {
            let color = if drag.annotation { NOTE } else { theme.primary };
            let target = geometry
                .destination(state, drag)
                .and_then(|id| geometry.rects.get(id.as_str()).copied());
            if let Some(rect) = target {
                cx.backend.stroke_rect(rect, color, 2.);
            }
            let rect = target.unwrap_or_else(|| Rect::xywh(drag.cursor.0, drag.cursor.1, 0., 0.));
            if let Some(curve) = geometry
                .rects
                .get(drag.source.as_str())
                .and_then(|from| Curve::between(*from, rect))
            {
                curve.paint(
                    cx,
                    color,
                    FlowStyle {
                        dashed: drag.annotation,
                        arrow: true,
                    },
                    false,
                );
            }
        } else if let Some(handles) = geometry.handles(state) {
            for (point, note) in handles {
                let active = ui.hover.filter(|hit| hit.center == (point.x, point.y));
                hovered = hovered.or(active);
                if active.is_some() {
                    cx.backend.fill_oval(square(point, 13.), theme.button_hover);
                }
                cx.backend.fill_oval(square(point, 11.), theme.background);
                cx.backend
                    .fill_oval(square(point, 10.), if note { NOTE } else { theme.primary });
                draw_icon(
                    cx.backend,
                    if note { Icon::Pencil } else { Icon::Plus },
                    square(point, 6.).origin,
                    12.,
                    Color::WHITE,
                    1.8,
                );
            }
        }
    }
    tooltip::paint(cx, state, canvas, hovered, view.now_ms);
    cx.backend.restore();
}

fn rename(state: &mut EditorState, id: NodeId) {
    if state.start_rename_layer(id) {
        if let Some(rename) = &mut state.ui.layer_rename {
            rename.input.select_all();
        }
    }
}

fn action(state: &mut EditorState, link: &Link, icon: Icon) {
    if icon == Icon::Trash {
        state.delete_prototype_selection();
        return;
    }
    if let LinkKind::Annotation { id, style, .. } = &link.kind {
        if icon == Icon::Pencil {
            rename(state, id.clone());
            return;
        }
        let next = FlowStyle {
            dashed: style.dashed ^ (icon == Icon::Minus),
            arrow: style.arrow ^ (icon == Icon::ArrowRight),
        };
        if state
            .edit_annotation(&link.source, &link.target, Some(link), next)
            .is_some()
        {
            state.editor_ui.prototype.selected = connections(state.active_children())
                .into_iter()
                .find(|item| matches!(&item.kind,LinkKind::Annotation{id:key,..} if id==key));
        }
    }
}

pub fn press(state: &mut EditorState, scene: &LayoutScene, canvas: Rect, point: Point2D) -> bool {
    state.editor_ui.prototype.hover = None;
    if !enabled(state) {
        return false;
    }
    let geometry = Geometry::new(&CanvasViewport::from_editor(state, scene), canvas);
    let drag = |source: NodeId, annotation: bool, original: Option<Link>| LinkDrag {
        source,
        annotation,
        original,
        cursor: (point.x, point.y),
        canvas: (
            canvas.origin.x,
            canvas.origin.y,
            canvas.size.x,
            canvas.size.y,
        ),
        revision: state.document_revision(),
    };
    if let Some(handles) = geometry.handles(state) {
        for (handle, note) in handles {
            if square(handle, 12.).contains(point) {
                state.editor_ui.prototype.drag =
                    Some(drag(state.selection.anchor.clone(), note, None));
                state.editor_ui.prototype.selected = None;
                return true;
            }
        }
    }
    let visibility = state.editor_ui.connection_visibility();
    let mut links = connections(state.active_children());
    links.retain(|link| visibility.shows(link.annotation()));
    if let Some(selected) = state
        .editor_ui
        .prototype
        .selected
        .clone()
        .filter(|link| state.selection.is_empty() && links.contains(link))
    {
        if let Some(path) = geometry.path(&selected) {
            for (pos, icon) in tools(&selected, &path) {
                if square(pos, 13.).contains(point) {
                    action(state, &selected, icon);
                    return true;
                }
            }
        }
    }
    for link in links.into_iter().rev() {
        let Some(path) = geometry.path(&link) else {
            continue;
        };
        if !link.editable() {
            continue;
        }
        if square(path.end, 10.).contains(point) {
            state.editor_ui.prototype.drag = Some(drag(
                link.source.clone(),
                link.annotation(),
                Some(link.clone()),
            ));
        } else if !(path.hit(point)
            || link.annotation() && square(path.middle, 12.).contains(point))
        {
            continue;
        }
        state.clear_selection();
        state.editor_ui.prototype.selected = Some(link);
        return true;
    }
    state.editor_ui.prototype = Default::default();
    false
}

pub fn move_drag(state: &mut EditorState, horizontal: f32, vertical: f32) -> bool {
    let Some(drag) = &mut state.editor_ui.prototype.drag else {
        return false;
    };
    drag.cursor = (horizontal, vertical);
    true
}

pub fn release(state: &mut EditorState, scene: &LayoutScene) -> bool {
    let Some(drag) = state.editor_ui.prototype.drag.take() else {
        return false;
    };
    if !enabled(state)
        || !state
            .editor_ui
            .connection_visibility()
            .shows(drag.annotation)
        || drag.revision != state.document_revision()
    {
        return true;
    }
    let (left, top, width, height) = drag.canvas;
    let geometry = Geometry::new(
        &CanvasViewport::from_editor(state, scene),
        Rect::xywh(left, top, width, height),
    );
    let Some(target) = geometry.destination(state, &drag) else {
        return true;
    };
    let original = drag.original.as_ref();
    if drag.annotation {
        let style = match original.map(|link| &link.kind) {
            Some(LinkKind::Annotation { style, .. }) => *style,
            _ => DEFAULT_NOTE,
        };
        if let Some(id) = state.edit_annotation(&drag.source, &target, original, style) {
            state.clear_selection();
            state.editor_ui.prototype.selected = None;
            if original.is_none() {
                rename(state, id);
            }
        }
    } else if state.edit_jump(&drag.source, original, Some(&target)) {
        state.editor_ui.prototype.selected = None;
    }
    true
}

pub fn cancel(state: &mut EditorState) -> bool {
    if std::mem::take(&mut state.editor_ui.prototype.menu_open) {
        return true;
    }
    if state.ui.layer_rename.is_some() {
        return false;
    }
    let ui = &mut state.editor_ui.prototype;
    let changed = ui.drag.is_some() || ui.selected.is_some();
    *ui = Default::default();
    changed
}
