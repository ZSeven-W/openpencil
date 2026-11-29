//! `SpatialAriaMirror` — spatially-positioned, incrementally-diffed ARIA DOM
//! overlay for the CanvasKit web shell (#57 + Program I-b §4.7).
//!
//! The editor renders to an opaque `<canvas>`, so a screen reader sees
//! nothing. Inspired by Flutter Web's `<flt-semantics>` architecture, this
//! module maintains a transparent overlay (`opacity: 0; pointer-events: none;`)
//! covering the canvas, with each `accesskit::Node` positioned at its real
//! screen bounding box (`left/top/width/height`). Normal pointer events pass
//! straight through to `<canvas>`, while mobile VoiceOver / TalkBack
//! Explore-by-Touch hits the exact painted controls and aligns the screen-reader
//! focus ring with the UI.
//!
//! ## Incremental Keyed Diffing
//!
//! Every update runs [`SpatialAriaState::diff`], keyed by `accesskit::NodeId`,
//! emitting minimal `Create` / `Update` / `Remove` patches. The container is
//! NEVER bulk-wiped on repaint, so an active screen-reader or keyboard focus
//! target survives repaints without focus churn.
//!
//! ## Live Announcements
//!
//! Dedicated `aria-live="polite"` (`role="status"`) and `aria-live="assertive"`
//! (`role="alert"`) regions let the host announce transient status updates and
//! validation alerts without disturbing the semantic tree.
//!
//! Compiled under both `canvaskit` and the wasm32-clean `web` stub feature.
#![cfg_attr(not(feature = "web"), allow(dead_code))]

use std::collections::{HashMap, HashSet};

use accesskit::{NodeId, Role, TreeUpdate};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement};

/// `data-*` attribute holding the stable `accesskit::NodeId` of a mirror
/// element. The event-routing layer reads it back to map a DOM event to a
/// host action.
pub(crate) const NODE_ID_ATTR: &str = "data-op-a11y-id";

/// DOM id of the spatially-positioned ARIA overlay container.
const CONTAINER_ID: &str = "op-a11y-mirror";
/// DOM id of the `aria-live="polite"` announcement region.
const POLITE_LIVE_ID: &str = "op-a11y-live-polite";
/// DOM id of the `aria-live="assertive"` announcement region.
const ASSERTIVE_LIVE_ID: &str = "op-a11y-live-assertive";

/// Overlay container covering the canvas without intercepting pointer input.
pub(crate) const SPATIAL_CONTAINER_STYLE: &str = "position:absolute;left:0;top:0;\
width:100%;height:100%;opacity:0;pointer-events:none;overflow:hidden;\
margin:0;padding:0;border:0;";

/// Visually hidden live-region style (not `display:none`, which silences AT).
const LIVE_REGION_STYLE: &str = "position:absolute;left:0;top:0;width:1px;height:1px;\
opacity:0;pointer-events:none;overflow:hidden;margin:0;padding:0;border:0;";

/// Politeness tier for screen-reader live announcements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivePoliteness {
    Polite,
    Assertive,
}

/// Normalized CSS pixel bounding box for one mirrored accessibility node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CssBounds {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl CssBounds {
    /// Convert an optional `accesskit::Rect` into integer CSS pixel bounds.
    pub fn from_accesskit(rect: Option<accesskit::Rect>, scale_x: f64, scale_y: f64) -> Self {
        let sx = if scale_x.is_finite() && scale_x > 0.0 {
            scale_x
        } else {
            1.0
        };
        let sy = if scale_y.is_finite() && scale_y > 0.0 {
            scale_y
        } else {
            1.0
        };
        let Some(r) = rect else {
            return Self {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
            };
        };
        let left = (r.x0 * sx).round() as i32;
        let top = (r.y0 * sy).round() as i32;
        let width = ((r.x1 - r.x0) * sx).round().max(0.0) as i32;
        let height = ((r.y1 - r.y0) * sy).round().max(0.0) as i32;
        Self {
            left,
            top,
            width,
            height,
        }
    }

    /// Format the inline CSS style for a spatially-positioned mirror node.
    pub fn to_node_style(self) -> String {
        format!(
            "position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;\
opacity:0;pointer-events:none;margin:0;padding:0;border:0;",
            self.left, self.top, self.width, self.height
        )
    }
}

/// Pure, DOM-free snapshot of one mirrored semantic node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpatialNodeSnapshot {
    pub id: NodeId,
    pub role: &'static str,
    pub label: String,
    pub bounds: CssBounds,
    pub selected: bool,
    pub disabled: bool,
}

impl SpatialNodeSnapshot {
    fn from_node(id: NodeId, node: &accesskit::Node, scale_x: f64, scale_y: f64) -> Self {
        // Label precedence: explicit value (e.g. property panel kind) wins over
        // static region label, matching what sighted users read.
        let label = node
            .value()
            .or_else(|| node.label())
            .unwrap_or("")
            .to_string();
        Self {
            id,
            role: aria_role_for(node.role()),
            label,
            bounds: CssBounds::from_accesskit(node.bounds(), scale_x, scale_y),
            selected: node.is_selected() == Some(true),
            disabled: node.is_disabled(),
        }
    }
}

/// Incremental DOM mutation emitted by [`SpatialAriaState::diff`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpatialAriaPatch {
    Create(SpatialNodeSnapshot),
    Update {
        prev: SpatialNodeSnapshot,
        next: SpatialNodeSnapshot,
    },
    Remove(NodeId),
}

/// Pure keyed diff engine backing [`SpatialAriaMirror`].
#[derive(Debug, Default)]
pub struct SpatialAriaState {
    nodes: HashMap<NodeId, SpatialNodeSnapshot>,
    focus: Option<NodeId>,
}

impl SpatialAriaState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Diff `tree` against the previously applied snapshots and return the
    /// minimal ordered set of `Remove` / `Create` / `Update` patches.
    ///
    /// Existing nodes whose id persists are updated in place (never removed and
    /// recreated), preserving DOM and screen-reader focus.
    pub fn diff(&mut self, tree: &TreeUpdate, scale_x: f64, scale_y: f64) -> Vec<SpatialAriaPatch> {
        let root_id = tree.tree.as_ref().map(|t| t.root);
        let mut seen: HashSet<NodeId> = HashSet::with_capacity(tree.nodes.len());
        let mut next_nodes: Vec<SpatialNodeSnapshot> = Vec::with_capacity(tree.nodes.len());

        for (id, node) in &tree.nodes {
            if Some(*id) == root_id {
                continue;
            }
            if seen.insert(*id) {
                next_nodes.push(SpatialNodeSnapshot::from_node(*id, node, scale_x, scale_y));
            }
        }

        let mut patches = Vec::new();

        // 1. Remove nodes no longer present in the tree (deterministic id order).
        let mut removed: Vec<NodeId> = self
            .nodes
            .keys()
            .copied()
            .filter(|id| !seen.contains(id))
            .collect();
        removed.sort_by_key(|id| id.0);
        for id in removed {
            self.nodes.remove(&id);
            patches.push(SpatialAriaPatch::Remove(id));
        }

        // 2. Create new nodes or patch changed nodes in place.
        for next in next_nodes {
            match self.nodes.get(&next.id) {
                None => {
                    self.nodes.insert(next.id, next.clone());
                    patches.push(SpatialAriaPatch::Create(next));
                }
                Some(prev) if prev != &next => {
                    let prev_owned = prev.clone();
                    self.nodes.insert(next.id, next.clone());
                    patches.push(SpatialAriaPatch::Update {
                        prev: prev_owned,
                        next,
                    });
                }
                Some(_) => {}
            }
        }

        self.focus = Some(tree.focus);
        patches
    }

    /// Number of currently mirrored semantic nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn focus(&self) -> Option<NodeId> {
        self.focus
    }
}

/// Pure helper that formats consecutive identical live-region messages with an
/// alternating trailing non-breaking space so screen readers re-announce them.
#[derive(Debug, Default)]
pub struct LiveRegionTracker {
    last_polite: String,
    last_assertive: String,
    toggle_polite: bool,
    toggle_assertive: bool,
}

impl LiveRegionTracker {
    pub fn next_text(&mut self, politeness: LivePoliteness, message: &str) -> Option<String> {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (last, toggle) = match politeness {
            LivePoliteness::Polite => (&mut self.last_polite, &mut self.toggle_polite),
            LivePoliteness::Assertive => (&mut self.last_assertive, &mut self.toggle_assertive),
        };
        let rendered = if last == trimmed {
            *toggle = !*toggle;
            if *toggle {
                format!("{trimmed}\u{00A0}")
            } else {
                trimmed.to_string()
            }
        } else {
            *last = trimmed.to_string();
            *toggle = false;
            trimmed.to_string()
        };
        Some(rendered)
    }
}

/// Spatially-positioned ARIA DOM overlay owning the container, keyed node map,
/// incremental diff state, and polite/assertive live announcement regions.
pub(crate) struct SpatialAriaMirror {
    document: Document,
    container: HtmlElement,
    live_polite: HtmlElement,
    live_assertive: HtmlElement,
    elements: HashMap<NodeId, HtmlElement>,
    state: SpatialAriaState,
    live_tracker: LiveRegionTracker,
    last_toast_ms: Option<u64>,
}

/// Backwards-compatible alias kept for existing callers inside `op-host-web`.
pub(crate) type A11yDomMirror = SpatialAriaMirror;

impl SpatialAriaMirror {
    /// Create or reuse the spatial overlay container and live regions as
    /// siblings of `canvas` (or under `<body>`).
    pub(crate) fn create(canvas: &web_sys::HtmlCanvasElement) -> Option<Self> {
        let document = canvas
            .owner_document()
            .or_else(|| web_sys::window().and_then(|w| w.document()))?;

        let container = Self::ensure_container(&document, canvas)?;
        let live_polite =
            Self::ensure_live_region(&document, canvas, POLITE_LIVE_ID, "status", "polite")?;
        let live_assertive =
            Self::ensure_live_region(&document, canvas, ASSERTIVE_LIVE_ID, "alert", "assertive")?;

        Some(Self {
            document,
            container,
            live_polite,
            live_assertive,
            elements: HashMap::new(),
            state: SpatialAriaState::new(),
            live_tracker: LiveRegionTracker::default(),
            last_toast_ms: None,
        })
    }

    fn ensure_container(
        document: &Document,
        canvas: &web_sys::HtmlCanvasElement,
    ) -> Option<HtmlElement> {
        match document.get_element_by_id(CONTAINER_ID) {
            Some(el) => {
                let html_el: HtmlElement = el.dyn_into::<HtmlElement>().ok()?;
                let _ = html_el.set_attribute("style", SPATIAL_CONTAINER_STYLE);
                Some(html_el)
            }
            None => {
                let el = document.create_element("div").ok()?;
                el.set_id(CONTAINER_ID);
                let el: HtmlElement = el.dyn_into::<HtmlElement>().ok()?;
                let _ = el.set_attribute("style", SPATIAL_CONTAINER_STYLE);
                let _ = el.set_attribute("role", "application");
                let _ = el.set_attribute("aria-label", "OpenPencil editor");
                Self::attach_sibling(document, canvas, &el);
                Some(el)
            }
        }
    }

    fn ensure_live_region(
        document: &Document,
        canvas: &web_sys::HtmlCanvasElement,
        id: &str,
        role: &str,
        politeness: &str,
    ) -> Option<HtmlElement> {
        match document.get_element_by_id(id) {
            Some(el) => el.dyn_into::<HtmlElement>().ok(),
            None => {
                let el = document.create_element("div").ok()?;
                el.set_id(id);
                let el: HtmlElement = el.dyn_into::<HtmlElement>().ok()?;
                let _ = el.set_attribute("style", LIVE_REGION_STYLE);
                let _ = el.set_attribute("role", role);
                let _ = el.set_attribute("aria-live", politeness);
                let _ = el.set_attribute("aria-atomic", "true");
                Self::attach_sibling(document, canvas, &el);
                Some(el)
            }
        }
    }

    fn attach_sibling(document: &Document, canvas: &web_sys::HtmlCanvasElement, el: &HtmlElement) {
        if let Some(parent) = canvas.parent_node() {
            let _ = parent.append_child(el);
        } else if let Some(body) = document.body() {
            let _ = body.append_child(el);
        }
    }

    /// Incrementally patch the spatial DOM overlay, scaling logical `accesskit`
    /// bounds into the canvas's rendered CSS pixel coordinate space.
    pub(crate) fn update_scaled(&mut self, tree: &TreeUpdate, scale_x: f64, scale_y: f64) {
        let prev_focus = self.state.focus();
        let patches = self.state.diff(tree, scale_x, scale_y);
        if patches.is_empty() && prev_focus == Some(tree.focus) {
            return;
        }

        let focus_was_in_mirror = self
            .document
            .active_element()
            .map(|active| self.container.contains(active.dyn_ref::<web_sys::Node>()))
            .unwrap_or(false);

        for patch in patches {
            match patch {
                SpatialAriaPatch::Remove(id) => {
                    if let Some(el) = self.elements.remove(&id) {
                        el.remove();
                    }
                }
                SpatialAriaPatch::Create(snapshot) => {
                    if let Some(el) = self.build_node_element(&snapshot) {
                        let _ = self.container.append_child(&el);
                        self.elements.insert(snapshot.id, el);
                    }
                }
                SpatialAriaPatch::Update { prev, next } => {
                    if let Some(el) = self.elements.get(&next.id) {
                        Self::patch_node_element(el, &prev, &next);
                    } else if let Some(el) = self.build_node_element(&next) {
                        let _ = self.container.append_child(&el);
                        self.elements.insert(next.id, el);
                    }
                }
            }
        }

        // Only move DOM focus if focus already lived inside the mirror AND the
        // logical focus target actually changed (or its element was recreated).
        if focus_was_in_mirror && prev_focus != Some(tree.focus) {
            if let Some(el) = self.elements.get(&tree.focus) {
                let _ = el.focus();
            }
        }
    }

    /// Announce a transient message through the `polite` or `assertive` live region.
    pub(crate) fn announce(&mut self, politeness: LivePoliteness, message: &str) {
        let Some(text) = self.live_tracker.next_text(politeness, message) else {
            return;
        };
        let target = match politeness {
            LivePoliteness::Polite => &self.live_polite,
            LivePoliteness::Assertive => &self.live_assertive,
        };
        target.set_text_content(Some(&text));
    }

    /// Announce a newly-raised editor toast once per `shown_at_ms` timestamp.
    pub(crate) fn announce_toast_once(
        &mut self,
        shown_at_ms: u64,
        politeness: LivePoliteness,
        message: &str,
    ) {
        if self.last_toast_ms == Some(shown_at_ms) {
            return;
        }
        self.last_toast_ms = Some(shown_at_ms);
        self.announce(politeness, message);
    }

    fn build_node_element(&self, snapshot: &SpatialNodeSnapshot) -> Option<HtmlElement> {
        let el = self.document.create_element("div").ok()?;
        let el: HtmlElement = el.dyn_into::<HtmlElement>().ok()?;
        let _ = el.set_attribute("role", snapshot.role);
        if !snapshot.label.is_empty() {
            let _ = el.set_attribute("aria-label", &snapshot.label);
        }
        if snapshot.selected {
            let _ = el.set_attribute("aria-selected", "true");
        }
        if snapshot.disabled {
            let _ = el.set_attribute("aria-disabled", "true");
        }
        let _ = el.set_attribute("tabindex", "0");
        let _ = el.set_attribute(NODE_ID_ATTR, &snapshot.id.0.to_string());
        let _ = el.set_attribute("style", &snapshot.bounds.to_node_style());
        Some(el)
    }

    fn patch_node_element(
        el: &HtmlElement,
        prev: &SpatialNodeSnapshot,
        next: &SpatialNodeSnapshot,
    ) {
        if prev.role != next.role {
            let _ = el.set_attribute("role", next.role);
        }
        if prev.label != next.label {
            if next.label.is_empty() {
                let _ = el.remove_attribute("aria-label");
            } else {
                let _ = el.set_attribute("aria-label", &next.label);
            }
        }
        if prev.selected != next.selected {
            if next.selected {
                let _ = el.set_attribute("aria-selected", "true");
            } else {
                let _ = el.remove_attribute("aria-selected");
            }
        }
        if prev.disabled != next.disabled {
            if next.disabled {
                let _ = el.set_attribute("aria-disabled", "true");
            } else {
                let _ = el.remove_attribute("aria-disabled");
            }
        }
        if prev.bounds != next.bounds {
            let _ = el.set_attribute("style", &next.bounds.to_node_style());
        }
    }

    /// The mirror container element — event-routing attaches delegated
    /// `focusin` / `click` listeners here.
    pub(crate) fn container(&self) -> &HtmlElement {
        &self.container
    }

    /// Resolve a DOM `EventTarget` (the focused / clicked element) back to
    /// its `accesskit::NodeId` by reading the `data-*` id attribute.
    /// Returns `None` for targets outside the mirror.
    pub(crate) fn node_id_for_target(target: &Element) -> Option<NodeId> {
        let raw = target.get_attribute(NODE_ID_ATTR)?;
        raw.parse::<u64>().ok().map(NodeId)
    }
}

/// Map an `accesskit::Role` to the closest standard ARIA role token.
pub(crate) fn aria_role_for(role: Role) -> &'static str {
    match role {
        Role::Window => "application",
        Role::Header => "banner",
        Role::Tree => "tree",
        Role::TreeItem => "treeitem",
        Role::Canvas | Role::Image | Role::GraphicsObject => "img",
        Role::Region => "region",
        Role::Figure => "figure",
        Role::Label => "note",
        Role::Toolbar => "toolbar",
        Role::Dialog => "dialog",
        Role::ListBox => "listbox",
        Role::Menu => "menu",
        Role::MenuItem => "menuitem",
        Role::Button => "button",
        Role::TextInput | Role::MultilineTextInput => "textbox",
        Role::CheckBox => "checkbox",
        Role::Slider => "slider",
        Role::Tab => "tab",
        Role::TabList => "tablist",
        Role::Heading => "heading",
        Role::Link => "link",
        Role::ListItem => "listitem",
        Role::Status => "status",
        Role::Alert => "alert",
        Role::Group | Role::GenericContainer => "group",
        _ => "group",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_node(role: Role, label: &str, bounds: Option<accesskit::Rect>) -> accesskit::Node {
        let mut n = accesskit::Node::new(role);
        n.set_label(label);
        if let Some(rect) = bounds {
            n.set_bounds(rect);
        }
        n
    }

    fn mk_tree(nodes: Vec<(NodeId, accesskit::Node)>, focus: NodeId) -> TreeUpdate {
        TreeUpdate {
            nodes,
            tree: Some(accesskit::Tree::new(NodeId(0))),
            tree_id: accesskit::TreeId::ROOT,
            focus,
        }
    }

    #[test]
    fn keyed_diff_creates_patches_in_place_and_removes_without_rebuilding_unchanged_nodes() {
        let mut state = SpatialAriaState::new();
        let rect_a = accesskit::Rect::new(10.0, 20.0, 110.0, 64.0);
        let rect_b = accesskit::Rect::new(200.0, 0.0, 440.0, 800.0);

        // Initial pass skips root NodeId(0) and creates 2 spatial nodes.
        let t1 = mk_tree(
            vec![
                (NodeId(0), mk_node(Role::Window, "Root", None)),
                (NodeId(1), mk_node(Role::Toolbar, "Toolbar", Some(rect_a))),
                (NodeId(2), mk_node(Role::Tree, "Layers", Some(rect_b))),
            ],
            NodeId(1),
        );
        let p1 = state.diff(&t1, 1.0, 1.0);
        assert_eq!(p1.len(), 2);
        assert!(matches!(p1[0], SpatialAriaPatch::Create(ref s) if s.id == NodeId(1)));
        assert!(matches!(p1[1], SpatialAriaPatch::Create(ref s) if s.id == NodeId(2)));
        assert_eq!(state.len(), 2);

        // Identical tree emits zero patches (no DOM churn).
        assert!(state.diff(&t1, 1.0, 1.0).is_empty());

        // Update NodeId(1) bounds/label, keep NodeId(2) untouched, add NodeId(3).
        let rect_a_moved = accesskit::Rect::new(12.0, 24.0, 132.0, 72.0);
        let t2 = mk_tree(
            vec![
                (NodeId(0), mk_node(Role::Window, "Root", None)),
                (
                    NodeId(1),
                    mk_node(Role::Toolbar, "Tools (Frame)", Some(rect_a_moved)),
                ),
                (NodeId(2), mk_node(Role::Tree, "Layers", Some(rect_b))),
                (
                    NodeId(3),
                    mk_node(
                        Role::Button,
                        "Export",
                        Some(accesskit::Rect::new(1180.0, 8.0, 1260.0, 40.0)),
                    ),
                ),
            ],
            NodeId(1),
        );
        let p2 = state.diff(&t2, 1.0, 1.0);
        assert_eq!(p2.len(), 2);
        assert!(
            matches!(
                &p2[0],
                SpatialAriaPatch::Update { next, .. }
                    if next.id == NodeId(1)
                        && next.label == "Tools (Frame)"
                        && next.bounds
                            == CssBounds {
                                left: 12,
                                top: 24,
                                width: 120,
                                height: 48
                            }
            ),
            "focused node must patch in place rather than remove+recreate: {p2:?}"
        );
        assert!(matches!(
            &p2[1],
            SpatialAriaPatch::Create(s) if s.id == NodeId(3) && s.role == "button"
        ));

        // Removing NodeId(2) emits only Remove(NodeId(2)).
        let t3 = mk_tree(
            vec![
                (NodeId(0), mk_node(Role::Window, "Root", None)),
                (
                    NodeId(1),
                    mk_node(Role::Toolbar, "Tools (Frame)", Some(rect_a_moved)),
                ),
                (
                    NodeId(3),
                    mk_node(
                        Role::Button,
                        "Export",
                        Some(accesskit::Rect::new(1180.0, 8.0, 1260.0, 40.0)),
                    ),
                ),
            ],
            NodeId(1),
        );
        let p3 = state.diff(&t3, 1.0, 1.0);
        assert_eq!(p3, vec![SpatialAriaPatch::Remove(NodeId(2))]);
        assert_eq!(state.len(), 2);
    }

    #[test]
    fn spatial_bounds_scale_to_css_pixels_and_format_overlay_style() {
        let bounds = CssBounds::from_accesskit(
            Some(accesskit::Rect::new(20.0, 40.0, 120.0, 90.0)),
            0.5,
            2.0,
        );
        assert_eq!(
            bounds,
            CssBounds {
                left: 10,
                top: 80,
                width: 50,
                height: 100
            }
        );
        let css = bounds.to_node_style();
        assert!(css.contains("position:absolute;left:10px;top:80px;width:50px;height:100px;"));
        assert!(css.contains("opacity:0;pointer-events:none;"));
        assert!(SPATIAL_CONTAINER_STYLE.contains("width:100%;height:100%"));
        assert!(SPATIAL_CONTAINER_STYLE.contains("opacity:0;pointer-events:none"));
    }

    #[test]
    fn live_region_tracker_handles_polite_assertive_and_repeated_messages() {
        let mut tracker = LiveRegionTracker::default();
        assert_eq!(tracker.next_text(LivePoliteness::Polite, "   "), None);
        assert_eq!(
            tracker.next_text(LivePoliteness::Polite, "Saved"),
            Some("Saved".to_string())
        );
        // Repeating the identical string alternates a trailing NBSP so AT re-reads it.
        assert_eq!(
            tracker.next_text(LivePoliteness::Polite, "Saved"),
            Some("Saved\u{00A0}".to_string())
        );
        assert_eq!(
            tracker.next_text(LivePoliteness::Polite, "Saved"),
            Some("Saved".to_string())
        );
        // Assertive tracks independently from polite.
        assert_eq!(
            tracker.next_text(LivePoliteness::Assertive, "Saved"),
            Some("Saved".to_string())
        );
    }

    #[test]
    fn known_roles_map_to_expected_aria_tokens() {
        assert_eq!(aria_role_for(Role::Window), "application");
        assert_eq!(aria_role_for(Role::Header), "banner");
        assert_eq!(aria_role_for(Role::Tree), "tree");
        assert_eq!(aria_role_for(Role::TreeItem), "treeitem");
        assert_eq!(aria_role_for(Role::Canvas), "img");
        assert_eq!(aria_role_for(Role::Toolbar), "toolbar");
        assert_eq!(aria_role_for(Role::Button), "button");
        assert_eq!(aria_role_for(Role::TextInput), "textbox");
        assert_eq!(aria_role_for(Role::MultilineTextInput), "textbox");
        assert_eq!(aria_role_for(Role::Group), "group");
        assert_eq!(aria_role_for(Role::GenericContainer), "group");
        assert_eq!(aria_role_for(Role::Dialog), "dialog");
        assert_eq!(aria_role_for(Role::ListBox), "listbox");
        assert_eq!(aria_role_for(Role::Menu), "menu");
    }

    #[test]
    fn unmapped_role_falls_back_to_group() {
        assert_eq!(aria_role_for(Role::Unknown), "group");
    }
}
