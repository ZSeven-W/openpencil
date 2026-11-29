//! OpenPencil Layers panel built on [`jian_kit::VirtualTree`], [`jian_kit::Badge`],
//! [`jian_kit::Switch`], and [`jian_kit::Separator`].

use jian_kit::prelude::*;
use jian_ops_schema::node::PenNode;
use jian_ui::prelude::*;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::{EditorState, NodeId};

/// Hierarchical layers panel backed by [`jian_kit::VirtualTree`] for `O(visible)`
/// rendering over large OpenPencil documents.
pub struct LayersTreePanel {
    pub theme: Theme,
    pub tree: Entity<VirtualTreeState>,
    pub viewport_height: f32,
    pub node_count: usize,
    pub show_hidden: bool,
    pub lock_edit: bool,
}

impl LayersTreePanel {
    /// Construct a layers panel populated from `state`'s active page children.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut node_count = 0usize;
        let roots = build_tree_nodes(state.active_children(), &mut node_count);
        let selected = if state.selection.anchor.is_real() {
            Some(state.selection.anchor.as_str().to_owned())
        } else {
            roots.first().map(|n| n.id.clone())
        };
        let row_height = theme.density.row_height();
        let tree = cx.new_entity(|_| {
            let mut tree_state = VirtualTreeState::new(roots, row_height);
            expand_uncollapsed_nodes(state, state.active_children(), &mut tree_state);
            tree_state.select(selected);
            tree_state
        });
        Self {
            theme,
            tree,
            viewport_height: 320.0,
            node_count,
            show_hidden: true,
            lock_edit: false,
        }
    }

    /// Rebuild the virtual tree from an updated [`EditorState`].
    pub fn sync_from_editor(&mut self, state: &EditorState, cx: &mut Context<Self>) {
        let mut count = 0usize;
        let roots = build_tree_nodes(state.active_children(), &mut count);
        self.node_count = count;
        let selected = if state.selection.anchor.is_real() {
            Some(state.selection.anchor.as_str().to_owned())
        } else {
            None
        };
        let row_height = self.theme.density.row_height();
        let expanded_ids = collect_expanded_ids(state, state.active_children());
        cx.defer(move |this, ctx| {
            let tree = this.tree.clone();
            ctx.update_entity(&tree, |tree_state, tctx| {
                let mut next = VirtualTreeState::new(roots, row_height);
                for id in expanded_ids {
                    next.expand(id);
                }
                next.select(selected);
                *tree_state = next;
                tctx.notify();
            });
        });
        cx.notify();
    }

    /// Update theme and density row metrics.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        let row_height = theme.density.row_height();
        cx.defer(move |this, ctx| {
            let tree = this.tree.clone();
            ctx.update_entity(&tree, |tree_state, tctx| {
                tree_state.row_height = row_height;
                tctx.notify();
            });
        });
        cx.notify();
    }

    /// Return the currently selected layer node ID, if any.
    pub fn selected_node_id(&self, app: &App) -> Option<String> {
        self.tree.read(app).selected_id().map(str::to_owned)
    }

    /// Programmatically select a layer node ID in the virtual tree.
    pub fn select_node(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let tree = self.tree.clone();
        cx.update_entity(&tree, |tree_state, tctx| {
            tree_state.select(id);
            tctx.notify();
        });
        cx.notify();
    }

    /// Apply the panel's selected node ID back onto [`EditorState`].
    pub fn apply_selection_to_editor(&self, state: &mut EditorState, app: &App) -> bool {
        let Some(selected) = self.selected_node_id(app) else {
            return false;
        };
        state.set_single_selection(NodeId::new(selected));
        true
    }
}

impl Render for LayersTreePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let selected_label = self
            .tree
            .read(cx.app())
            .selected_id()
            .unwrap_or("None")
            .to_owned();
        let this_vis = cx.entity();
        let this_lock = cx.entity();

        v_flex()
            .id("op-kit-layers-panel")
            .size_full()
            .p(pad)
            .gap(gap)
            .rounded(theme.radius_lg)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .a11y_role(jian_ui::accesskit::Role::Region)
            .a11y_label("Layers Panel")
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap(6.0)
                            .items_center()
                            .child(
                                text("Layers")
                                    .size(theme.density.font_size())
                                    .weight(700)
                                    .color(theme.text_primary),
                            )
                            .child(
                                Badge::new("op-kit-layers-count", format!("{}", self.node_count))
                                    .variant(BadgeVariant::Default)
                                    .theme(theme),
                            ),
                    )
                    .child(
                        Badge::new(
                            "op-kit-layers-selected-badge",
                            format!("Sel: {selected_label}"),
                        )
                        .variant(BadgeVariant::Outline)
                        .theme(theme),
                    ),
            )
            .child(Separator::horizontal("op-kit-layers-sep-top").theme(theme))
            .child(
                h_flex()
                    .w_full()
                    .gap(gap)
                    .items_center()
                    .child(
                        Switch::new("op-kit-layers-show-hidden", "Visible", self.show_hidden)
                            .theme(theme)
                            .on_change(move |checked, _, app| {
                                this_vis.update(app, |panel, ctx| {
                                    panel.show_hidden = checked;
                                    ctx.notify();
                                });
                            }),
                    )
                    .child(
                        Switch::new("op-kit-layers-lock-toggle", "Locked", self.lock_edit)
                            .theme(theme)
                            .on_change(move |checked, _, app| {
                                this_lock.update(app, |panel, ctx| {
                                    panel.lock_edit = checked;
                                    ctx.notify();
                                });
                            }),
                    ),
            )
            .child(Separator::horizontal("op-kit-layers-sep-tree").theme(theme))
            .child(
                VirtualTree::new(
                    "op-kit-layers-tree",
                    self.tree.clone(),
                    self.viewport_height,
                )
                .theme(theme),
            )
    }
}

fn build_tree_nodes(nodes: &[PenNode], counter: &mut usize) -> Vec<TreeNode> {
    nodes
        .iter()
        .map(|node| {
            *counter += 1;
            let base = node.base();
            let label = base
                .name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| node_kind_fallback(node).to_owned());
            match node.children() {
                Some(children) if !children.is_empty() => {
                    TreeNode::branch(base.id.clone(), label, build_tree_nodes(children, counter))
                }
                _ => TreeNode::leaf(base.id.clone(), label),
            }
        })
        .collect()
}

fn expand_uncollapsed_nodes(state: &EditorState, nodes: &[PenNode], tree: &mut VirtualTreeState) {
    for id in collect_expanded_ids(state, nodes) {
        tree.expand(id);
    }
}

fn collect_expanded_ids(state: &EditorState, nodes: &[PenNode]) -> Vec<String> {
    let mut out = Vec::new();
    collect_expanded_recursive(state, nodes, &mut out);
    out
}

fn collect_expanded_recursive(state: &EditorState, nodes: &[PenNode], out: &mut Vec<String>) {
    for node in nodes {
        if let Some(children) = node.children() {
            if !children.is_empty() {
                let id = node.base().id.clone();
                let canon = NodeId::new(id.clone());
                if !state.editor_ui.collapsed_layers.contains(&canon) {
                    out.push(id);
                }
                collect_expanded_recursive(state, children, out);
            }
        }
    }
}

fn node_kind_fallback(node: &PenNode) -> &'static str {
    match node {
        PenNode::Frame(_) => "Frame",
        PenNode::Group(_) => "Group",
        PenNode::Rectangle(_) => "Rectangle",
        PenNode::Ellipse(_) => "Ellipse",
        PenNode::Line(_) => "Line",
        PenNode::Polygon(_) => "Polygon",
        PenNode::Path(_) => "Path",
        PenNode::Text(_) => "Text",
        PenNode::Image(_) => "Image",
        PenNode::IconFont(_) => "Icon",
        PenNode::Ref(_) => "Instance",
        _ => "Layer",
    }
}
