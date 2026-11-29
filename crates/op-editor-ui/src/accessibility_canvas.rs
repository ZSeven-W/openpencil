//! Layer-3 Canvas `SceneNode` Semantic Tree projection (spec §4.7).
//!
//! Projects visible [`SceneNode`]s from the layout-resolved [`LayoutScene`]
//! into `accesskit::Node`s parented under the editor's `CanvasViewport`
//! region (`CANVAS_WIDGET_ID`), with viewport-transformed screen-space bounds,
//! semantic roles, document names/text values, selection state, and lock state.
//!
//! Shared verbatim by `op-host-native` (AccessKit desktop screen readers) and
//! `op-host-web` (`SpatialAriaMirror` for mobile VoiceOver / TalkBack
//! Explore-by-Touch).

use accesskit::{Action, Node, NodeId as AkNodeId, Rect as AkRect, Role};
use op_editor_core::walkers::find_node;
use op_editor_core::{EditorState, NodeId as CoreNodeId, PenNodeExt};

use crate::layout_scene::{LayoutScene, NodeKind, SceneNode};
use crate::Rect;

/// High-bit tag separating Layer-3 canvas `SceneNode` AccessKit ids from
/// top-level editor [`WidgetId`](crate::widgets::WidgetId)s (`0..100_000`).
pub const CANVAS_SCENE_NODE_ID_MASK: u64 = 1u64 << 62;

/// Maximum number of projected Layer-3 canvas nodes emitted per frame so very
/// large documents stay responsive for assistive technologies.
pub const MAX_CANVAS_A11Y_NODES: usize = 256;

/// Projected Layer-3 canvas semantic subtree ready to attach under the
/// `CanvasViewport` AccessKit node.
#[derive(Debug, Default)]
pub struct CanvasA11yProjection {
    /// Direct child ids to attach to the `CanvasViewport` node.
    pub root_children: Vec<AkNodeId>,
    /// All projected canvas scene nodes in paint / reading order.
    pub nodes: Vec<(AkNodeId, Node)>,
}

/// Deterministically map a `.op` canvas [`SceneNode::id`] to a non-colliding
/// [`accesskit::NodeId`] in the Layer-3 canvas namespace.
pub fn canvas_scene_node_id(scene_id: &str) -> AkNodeId {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    for byte in scene_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    let masked = (hash & !CANVAS_SCENE_NODE_ID_MASK).max(1);
    AkNodeId(CANVAS_SCENE_NODE_ID_MASK | masked)
}

/// Returns `true` when `raw_id` belongs to the Layer-3 canvas scene namespace.
#[inline]
pub fn is_canvas_scene_node_id(raw_id: u64) -> bool {
    (raw_id & CANVAS_SCENE_NODE_ID_MASK) != 0
}

/// Map a [`SceneNode`] kind (and optional bitmap fill) to its closest semantic
/// [`accesskit::Role`].
pub fn role_for_scene_node(node: &SceneNode) -> Role {
    if node.image_src.is_some() {
        return Role::Image;
    }
    match &node.kind {
        NodeKind::Frame => Role::Region,
        NodeKind::Group => Role::Group,
        NodeKind::Text => Role::Label,
        NodeKind::Rect
        | NodeKind::Ellipse
        | NodeKind::Polygon
        | NodeKind::Line
        | NodeKind::Path => Role::GraphicsObject,
        NodeKind::Other(kind) if kind == "image" || kind == "icon_font" => Role::Image,
        NodeKind::Other(_) => Role::Group,
    }
}

/// Project visible [`LayoutScene`] objects into screen-space `accesskit::Node`s
/// relative to `canvas_rect` and `state.viewport`.
pub fn project_canvas_scene_nodes(
    state: &EditorState,
    scene: &LayoutScene,
    canvas_rect: Rect,
) -> CanvasA11yProjection {
    let mut projection = CanvasA11yProjection::default();
    if canvas_rect.size.x <= 0.0 || canvas_rect.size.y <= 0.0 {
        return projection;
    }
    let Some(page) = scene.active_page() else {
        return projection;
    };
    for root in &page.children {
        if projection.nodes.len() >= MAX_CANVAS_A11Y_NODES {
            break;
        }
        if let Some(child_id) = walk_scene_node(state, root, canvas_rect, &mut projection.nodes) {
            projection.root_children.push(child_id);
        }
    }
    projection
}

/// Resolve an incoming Layer-3 AccessKit target id back to `(scene_id, locked)`.
pub fn find_scene_node_by_a11y_target(scene: &LayoutScene, target: u64) -> Option<(&str, bool)> {
    if !is_canvas_scene_node_id(target) {
        return None;
    }
    let page = scene.active_page()?;
    for root in &page.children {
        if let Some(found) = find_in_subtree(root, target) {
            return Some(found);
        }
    }
    None
}

fn find_in_subtree(node: &SceneNode, target: u64) -> Option<(&str, bool)> {
    if node.hidden {
        return None;
    }
    if canvas_scene_node_id(&node.id).0 == target {
        return Some((node.id.as_str(), node.locked));
    }
    for child in &node.children {
        if let Some(found) = find_in_subtree(child, target) {
            return Some(found);
        }
    }
    None
}

fn scene_bounds_to_screen(node: &SceneNode, state: &EditorState, canvas_rect: Rect) -> AkRect {
    let zoom = state.viewport.zoom.max(0.01);
    let x0 = f64::from(canvas_rect.origin.x + node.bounds.origin.x * zoom + state.viewport.pan_x);
    let y0 = f64::from(canvas_rect.origin.y + node.bounds.origin.y * zoom + state.viewport.pan_y);
    let w = f64::from((node.bounds.size.x * zoom).max(0.0));
    let h = f64::from((node.bounds.size.y * zoom).max(0.0));
    AkRect {
        x0,
        y0,
        x1: x0 + w,
        y1: y0 + h,
    }
}

fn intersects_canvas(bounds: AkRect, canvas_rect: Rect) -> bool {
    let cx0 = f64::from(canvas_rect.origin.x);
    let cy0 = f64::from(canvas_rect.origin.y);
    let cx1 = cx0 + f64::from(canvas_rect.size.x);
    let cy1 = cy0 + f64::from(canvas_rect.size.y);
    bounds.x1 >= cx0 && bounds.x0 <= cx1 && bounds.y1 >= cy0 && bounds.y0 <= cy1
}

fn describe_scene_node(state: &EditorState, node: &SceneNode, selected: bool) -> String {
    let kind_label = if node.image_src.is_some() {
        "Image"
    } else {
        node.kind.label()
    };
    let doc_name = CoreNodeId::new_opt(node.id.as_str())
        .and_then(|id| find_node(state.active_children(), &id))
        .and_then(|pen| pen.base().name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let primary = if let Some(name) = doc_name {
        format!("{kind_label}: {name}")
    } else if let Some(text) = node
        .text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let snippet: String = text.chars().take(48).collect();
        format!("{kind_label}: {snippet}")
    } else if !node.id.is_empty() {
        format!("{kind_label} {}", node.id)
    } else {
        kind_label.to_owned()
    };

    match (selected, node.locked) {
        (true, true) => format!("{primary}, selected, locked"),
        (true, false) => format!("{primary}, selected"),
        (false, true) => format!("{primary}, locked"),
        (false, false) => primary,
    }
}

fn walk_scene_node(
    state: &EditorState,
    node: &SceneNode,
    canvas_rect: Rect,
    out: &mut Vec<(AkNodeId, Node)>,
) -> Option<AkNodeId> {
    if node.hidden || out.len() >= MAX_CANVAS_A11Y_NODES {
        return None;
    }
    let selected = CoreNodeId::new_opt(node.id.as_str())
        .map(|id| state.is_selected(&id))
        .unwrap_or(false);
    let screen_bounds = scene_bounds_to_screen(node, state, canvas_rect);

    // Reserve slot so parent precedes children in deterministic paint order.
    let slot_index = out.len();
    let ak_id = canvas_scene_node_id(&node.id);
    let mut ak_node = Node::new(role_for_scene_node(node));
    ak_node.set_label(describe_scene_node(state, node, selected));
    ak_node.set_bounds(screen_bounds);
    if matches!(node.kind, NodeKind::Text) {
        if let Some(text) = node.text.as_deref().filter(|s| !s.is_empty()) {
            ak_node.set_value(text);
        }
    }
    if selected {
        ak_node.set_selected(true);
    }
    if node.locked {
        ak_node.set_disabled();
    } else {
        ak_node.add_action(Action::Focus);
        ak_node.add_action(Action::Click);
    }
    out.push((ak_id, ak_node));

    let mut child_ids = Vec::new();
    for child in &node.children {
        if out.len() >= MAX_CANVAS_A11Y_NODES {
            break;
        }
        if let Some(cid) = walk_scene_node(state, child, canvas_rect, out) {
            child_ids.push(cid);
        }
    }

    // Drop completely offscreen leaf nodes (keeping selected nodes or containers
    // whose descendants intersect the viewport).
    if child_ids.is_empty() && !selected && !intersects_canvas(screen_bounds, canvas_rect) {
        out.truncate(slot_index);
        return None;
    }

    if !child_ids.is_empty() {
        out[slot_index].1.set_children(child_ids);
    }
    Some(ak_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_scene::ScenePage;

    fn leaf_with_bounds(id: &str, kind: NodeKind, bounds: Rect) -> SceneNode {
        let mut node = SceneNode::leaf(id, kind);
        node.bounds = bounds;
        node
    }

    fn sample_scene() -> LayoutScene {
        let mut frame = leaf_with_bounds(
            "frame-1",
            NodeKind::Frame,
            Rect::xywh(40.0, 60.0, 320.0, 200.0),
        );
        let mut title = leaf_with_bounds(
            "text-1",
            NodeKind::Text,
            Rect::xywh(60.0, 80.0, 180.0, 28.0),
        );
        title.text = Some("Hero Headline".into());
        let mut img = leaf_with_bounds(
            "img-1",
            NodeKind::Rect,
            Rect::xywh(60.0, 120.0, 120.0, 80.0),
        );
        img.image_src = Some("asset://banner.png".into());
        let mut locked = leaf_with_bounds(
            "lock-1",
            NodeKind::Ellipse,
            Rect::xywh(200.0, 120.0, 48.0, 48.0),
        );
        locked.locked = true;
        let mut hidden = leaf_with_bounds(
            "hidden-1",
            NodeKind::Rect,
            Rect::xywh(10.0, 10.0, 20.0, 20.0),
        );
        hidden.hidden = true;
        frame.children = vec![title, img, locked, hidden];
        LayoutScene {
            pages: vec![ScenePage {
                id: "page-1".into(),
                name: "Page 1".into(),
                children: vec![frame],
            }],
            active_page_index: 0,
        }
    }

    #[test]
    fn projects_visible_canvas_nodes_with_roles_bounds_selection_and_locks() {
        let mut state = EditorState::new();
        state.viewport.zoom = 2.0;
        state.viewport.pan_x = 10.0;
        state.viewport.pan_y = 20.0;
        state.set_single_selection(CoreNodeId::new("text-1"));

        let scene = sample_scene();
        let canvas = Rect::xywh(240.0, 40.0, 800.0, 600.0);
        let proj = project_canvas_scene_nodes(&state, &scene, canvas);

        assert_eq!(proj.root_children, vec![canvas_scene_node_id("frame-1")]);
        // Hidden node excluded -> frame + text + image + locked ellipse = 4 nodes.
        assert_eq!(proj.nodes.len(), 4);

        let (_, frame_node) = proj
            .nodes
            .iter()
            .find(|(id, _)| *id == canvas_scene_node_id("frame-1"))
            .expect("frame projected");
        assert_eq!(frame_node.role(), Role::Region);
        assert_eq!(frame_node.children().len(), 3);
        let fb = frame_node.bounds().expect("frame bounds");
        // x0 = 240 + 40*2 + 10 = 330, y0 = 40 + 60*2 + 20 = 180, w = 640, h = 400
        assert_eq!((fb.x0, fb.y0, fb.x1, fb.y1), (330.0, 180.0, 970.0, 580.0));

        let (_, text_node) = proj
            .nodes
            .iter()
            .find(|(id, _)| *id == canvas_scene_node_id("text-1"))
            .expect("text projected");
        assert_eq!(text_node.role(), Role::Label);
        assert_eq!(text_node.value(), Some("Hero Headline"));
        assert_eq!(text_node.is_selected(), Some(true));
        assert!(text_node.label().unwrap_or("").contains("selected"));

        let (_, img_node) = proj
            .nodes
            .iter()
            .find(|(id, _)| *id == canvas_scene_node_id("img-1"))
            .expect("image projected");
        assert_eq!(img_node.role(), Role::Image);

        let (_, locked_node) = proj
            .nodes
            .iter()
            .find(|(id, _)| *id == canvas_scene_node_id("lock-1"))
            .expect("locked node projected");
        assert!(locked_node.is_disabled());
        assert!(locked_node.label().unwrap_or("").contains("locked"));

        let found = find_scene_node_by_a11y_target(&scene, canvas_scene_node_id("text-1").0);
        assert_eq!(found, Some(("text-1", false)));
        let found_locked = find_scene_node_by_a11y_target(&scene, canvas_scene_node_id("lock-1").0);
        assert_eq!(found_locked, Some(("lock-1", true)));
        assert_eq!(
            find_scene_node_by_a11y_target(&scene, canvas_scene_node_id("hidden-1").0),
            None
        );
    }
}
