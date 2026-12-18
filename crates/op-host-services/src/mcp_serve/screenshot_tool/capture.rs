use super::*;
use op_editor_core::prototype::{connections, ConnectionVisibility};
use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::widgets::canvas_prototype_connections::Overlay;
use op_editor_ui::{Point2D, Rect};
use op_render_export::{encode_png_rgba8, node_bounds, with_default_wgpu_rasterizer};

type Args = BTreeMap<String, String>;

fn number(args: &Args, key: &str, default: f32) -> Result<f32, String> {
    match args.get(key) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.)
            .ok_or_else(|| format!("{key} must be positive")),
    }
}

fn flag(args: &Args, key: &str) -> Result<bool, String> {
    args.get(key).map_or(Ok(false), |value| {
        value.parse().map_err(|_| format!("{key} must be boolean"))
    })
}

fn merge(left: Rect, right: Rect) -> Rect {
    let min_x = left.origin.x.min(right.origin.x);
    let min_y = left.origin.y.min(right.origin.y);
    Rect::xywh(
        min_x,
        min_y,
        (left.origin.x + left.size.x).max(right.origin.x + right.size.x) - min_x,
        (left.origin.y + left.size.y).max(right.origin.y + right.size.y) - min_y,
    )
}

impl GetScreenshot {
    pub(super) fn capture(&self, args: &Args) -> Result<ToolOutcome, String> {
        let selectors = ["nodeId", "nodeIds", "pageId"];
        if selectors
            .iter()
            .filter(|key| args.contains_key(**key))
            .count()
            != 1
        {
            return Err("Choose exactly one of nodeId, nodeIds or pageId".into());
        }
        let visibility = ConnectionVisibility {
            jumps: flag(args, "includePrototypeConnections")?,
            notes: flag(args, "includeFlowAnnotations")?,
        };
        let mut state = self.state.clone();
        let other_scene;
        let mut page = self.scene.active_page().ok_or("No active page")?;
        let implicit = state
            .as_ref()
            .is_some_and(|state| state.doc.pages.is_none());
        if let Some(id) = args.get("pageId").filter(|id| {
            id.as_str() != "active" && **id != page.id && !(implicit && id.as_str() == "0")
        }) {
            let state = state.as_mut().ok_or("Page not found")?;
            state.ui.active_page_index = state
                .doc
                .pages
                .as_ref()
                .and_then(|pages| pages.iter().position(|candidate| candidate.id == *id))
                .ok_or("Page not found")?;
            other_scene = op_pen_loader::editor_state_to_active_page_layout_scene(state);
            page = other_scene.active_page().ok_or("Page not found")?;
        }
        let selected;
        let nodes: &[SceneNode] = if args.contains_key("pageId") {
            &page.children
        } else {
            let ids: Vec<String> = if let Some(raw) = args.get("nodeIds") {
                serde_json::from_str(raw).map_err(|_| "nodeIds must be an array of board IDs")?
            } else {
                let id = args["nodeId"].trim();
                vec![if id == "root" {
                    self.root_node_id.clone().ok_or("No root")?
                } else {
                    id.to_owned()
                }]
            };
            if ids.is_empty() || ids.len() > 256 {
                return Err("Provide 1 to 256 IDs".into());
            }
            if args.contains_key("nodeIds") {
                selected = page
                    .children
                    .iter()
                    .filter(|node| !node.hidden && ids.contains(&node.id))
                    .cloned()
                    .collect::<Vec<_>>();
                if selected.len() != ids.len() {
                    return Err("Use distinct visible top-level IDs on the active page".into());
                }
                &selected
            } else {
                std::slice::from_ref(
                    page.find(&ids[0])
                        .filter(|node| !node.hidden)
                        .ok_or("Unknown or hidden node")?,
                )
            }
        };
        let bounds = nodes
            .iter()
            .filter_map(node_bounds)
            .reduce(merge)
            .ok_or("Empty capture")?;
        let links = if visibility.jumps || visibility.notes {
            connections(
                &state
                    .as_ref()
                    .ok_or("Prototype data unavailable")?
                    .prototype_roots(),
            )
        } else {
            Vec::new()
        };
        let max_width = number(args, "maxWidth", f32::INFINITY)?.floor();
        let max_height = number(args, "maxHeight", f32::INFINITY)?.floor();
        let mut scale = number(args, "scale", 1.)?;
        if scale > 8. || max_width < 1. || max_height < 1. {
            return Err("Use scale <= 8 and dimensions >= 1".into());
        }
        let zero = Point2D::new(0., 0.);
        let mut overlay = Overlay::new(nodes, &links, visibility, zero, 1.);
        let crop = overlay
            .bounds()
            .map_or(bounds, |extra| merge(bounds, extra));
        scale = scale
            .min(max_width / crop.size.x)
            .min(max_height / crop.size.y);
        if !scale.is_finite() || scale < 0.000001 {
            return Err("Invalid scale or bounds".into());
        }
        let frame = with_default_wgpu_rasterizer(|renderer| {
            renderer.render_with_overlay(nodes, crop, scale, 0., true, |cx, origin, scale| {
                if !links.is_empty() {
                    cx.backend.save();
                    cx.backend.translate(origin);
                    cx.backend.scale(Point2D::new(scale, scale), zero);
                    overlay.paint(cx, zero);
                    cx.backend.restore();
                }
            })
        })
        .map_err(|err| err.to_string())?;
        let bytes = encode_png_rgba8(&frame.pixels, frame.width, frame.height)
            .map_err(|err| err.to_string())?;
        let id = args
            .get("nodeId")
            .map(String::as_str)
            .unwrap_or(if implicit { "0" } else { &page.id });
        Ok(image(&bytes, id))
    }
}
