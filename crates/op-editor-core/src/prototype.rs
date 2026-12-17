use crate::interaction_edit::{
    events_map, quote_literal, static_navigation_path, InteractionTrigger,
};
use crate::pen_node_ext::PenNodeExt;
use crate::{
    editor_ui_state::EditorUiState, walkers, CollabGatePolicy, CollabUiRole, EditorCommand,
    EditorState, NodeId,
};
use jian_ops_schema::node::PenNode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const FLOW_ROLE: &str = "openpencil.flow.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionVisibility {
    pub jumps: bool,
    pub notes: bool,
}

impl ConnectionVisibility {
    pub const ALL: Self = Self {
        jumps: true,
        notes: true,
    };
    pub const NONE: Self = Self {
        jumps: false,
        notes: false,
    };

    pub fn shows(self, annotation: bool) -> bool {
        if annotation {
            self.notes
        } else {
            self.jumps
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PrototypeUi {
    pub menu_open: bool,
    pub selected: Option<Link>,
    pub drag: Option<LinkDrag>,
    pub hover: Option<PrototypeHover>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrototypeHover {
    pub center: (f32, f32),
    pub label: &'static str,
    pub since_ms: u64,
}

#[derive(Clone, Debug)]
pub struct LinkDrag {
    pub source: NodeId,
    pub annotation: bool,
    pub original: Option<Link>,
    pub cursor: (f32, f32),
    pub canvas: (f32, f32, f32, f32),
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub source: NodeId,
    pub target: NodeId,
    pub kind: LinkKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkKind {
    Jump {
        trigger: String,
        index: usize,
        editable: bool,
    },
    Annotation {
        id: NodeId,
        label: String,
        style: FlowStyle,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowStyle {
    pub dashed: bool,
    pub arrow: bool,
}

#[derive(Serialize, Deserialize)]
struct Binding {
    from: String,
    to: String,
    style: FlowStyle,
}

impl Link {
    pub fn editable(&self) -> bool {
        !matches!(
            self.kind,
            LinkKind::Jump {
                editable: false,
                ..
            }
        )
    }

    pub fn annotation(&self) -> bool {
        matches!(self.kind, LinkKind::Annotation { .. })
    }
}

fn binding(node: &PenNode) -> Option<Binding> {
    let base = node.base();
    if !matches!(node, PenNode::Line(_))
        || base.role.as_deref() != Some(FLOW_ROLE)
        || base.visible != Some(false)
    {
        return None;
    }
    serde_json::from_str(base.explain.as_deref()?).ok()
}

pub(crate) fn is_flow_annotation(node: &PenNode) -> bool {
    binding(node).is_some()
}

pub fn screens(roots: &[PenNode]) -> HashMap<&str, Option<&str>> {
    let mut screens = HashMap::new();
    for root in roots {
        if let Some(path) = root.screen().filter(|path| !path.is_empty()) {
            screens
                .entry(path)
                .and_modify(|target| *target = None)
                .or_insert(Some(root.id_str()));
        }
    }
    screens
}

pub fn connections(roots: &[PenNode]) -> Vec<Link> {
    let screens = screens(roots);
    let mut links = Vec::new();
    for root in roots {
        if let Some(note) = binding(root) {
            if let (Some(source), Some(target)) =
                (NodeId::new_opt(note.from), NodeId::new_opt(note.to))
            {
                links.push(Link {
                    source,
                    target,
                    kind: LinkKind::Annotation {
                        id: NodeId::new(root.id_str()),
                        label: root.base().name.clone().unwrap_or_default(),
                        style: note.style,
                    },
                });
            }
            continue;
        }
        if screens.is_empty() {
            continue;
        }
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if let Some(children) = node.children() {
                pending.extend(children);
            }
            let Some(events) = node.events() else {
                continue;
            };
            let mut seen = HashMap::<&str, usize>::new();
            for (trigger, actions) in events_map(Some(events)) {
                let Some(actions) = actions.as_array() else {
                    continue;
                };
                for (index, action) in actions.iter().enumerate() {
                    let Some(path) = static_navigation_path(action) else {
                        continue;
                    };
                    let Some(&Some(target)) = screens.get(path.as_str()) else {
                        continue;
                    };
                    if target == root.id_str() {
                        continue;
                    }
                    if let Some(&prior) = seen.get(target) {
                        if let LinkKind::Jump { editable, .. } = &mut links[prior].kind {
                            *editable = false;
                        }
                        continue;
                    }
                    seen.insert(target, links.len());
                    links.push(Link {
                        source: NodeId::new(node.id_str()),
                        target: NodeId::new(target),
                        kind: LinkKind::Jump {
                            trigger: trigger.clone(),
                            index,
                            editable: InteractionTrigger::from_key(&trigger).is_some()
                                && actions.len() == 1,
                        },
                    });
                }
            }
        }
    }
    links
}

impl EditorUiState {
    fn is_prototype_viewer(&self) -> bool {
        self.collab
            .authenticated_session()
            .is_some_and(|session| session.role == CollabUiRole::Viewer)
    }

    pub fn connection_visibility(&self) -> ConnectionVisibility {
        if self.is_prototype_viewer() {
            self.viewer_connections
        } else {
            self.editor_connections
        }
    }

    pub fn prototype_connections_visible(&self) -> bool {
        self.connection_visibility() != ConnectionVisibility::NONE
    }

    pub fn set_connection_visibility(&mut self, visibility: ConnectionVisibility) {
        self.prototype = Default::default();
        if self.is_prototype_viewer() {
            self.viewer_connections = visibility;
        } else {
            self.editor_connections = visibility;
        }
    }

    pub fn toggle_prototype_connections(&mut self) {
        self.set_connection_visibility(if self.prototype_connections_visible() {
            ConnectionVisibility::NONE
        } else {
            ConnectionVisibility::ALL
        });
    }

    pub fn can_edit_prototype_connections(&self) -> bool {
        CollabGatePolicy::from(&self.collab)
            .check_document_access()
            .is_ok()
    }
}

impl EditorState {
    fn write_link_patch(&mut self, command: EditorCommand) -> bool {
        let snapshot = self.snapshot_for_history();
        if !self.apply(command) {
            return false;
        }
        self.history_push_past(snapshot);
        true
    }

    pub fn edit_jump(
        &mut self,
        source: &NodeId,
        original: Option<&Link>,
        destination: Option<&NodeId>,
    ) -> bool {
        self.jump_command(source, original, destination)
            .is_some_and(|command| self.write_link_patch(command))
    }

    pub fn jump_command(
        &self,
        source: &NodeId,
        original: Option<&Link>,
        destination: Option<&NodeId>,
    ) -> Option<EditorCommand> {
        if !self.editor_ui.can_edit_prototype_connections() || !self.is_editable(source) {
            return None;
        }
        let roots = self.active_children();
        let node = walkers::find_node(roots, source)?;
        let mut handlers = events_map(node.events());
        let path = if let Some(target) = destination {
            let root = roots.iter().find(|root| root.id_str() == target.as_str())?;
            let route = root.screen()?;
            if screens(roots).get(route) != Some(&Some(target.as_str()))
                || source == target
                || walkers::descendant_contains(root, source)
                || root.base().visible == Some(false)
            {
                return None;
            }
            Some(Value::String(quote_literal(route)))
        } else {
            None
        };
        if let Some(link) = original {
            if link.source != *source
                || Some(&link.target) == destination
                || !connections(roots).contains(link)
            {
                return None;
            }
            let LinkKind::Jump {
                trigger,
                index,
                editable: true,
            } = &link.kind
            else {
                return None;
            };
            if let Some(path) = path {
                let fields = handlers
                    .get_mut(trigger)
                    .and_then(|list| list.get_mut(*index))
                    .and_then(Value::as_object_mut)?;
                let body = fields.values_mut().next()?;
                if body.is_object() {
                    body["path"] = path;
                } else {
                    *body = path;
                }
            } else {
                handlers.remove(trigger);
            }
        } else {
            let path = path?;
            if handlers
                .get("onTap")
                .is_some_and(|list| !list.as_array().is_some_and(Vec::is_empty))
            {
                return None;
            }
            handlers.insert("onTap".into(), json!([{"push": path}]));
        }
        let events = if handlers.is_empty() {
            Value::Null
        } else {
            Value::Object(handlers)
        };
        Some(EditorCommand::PatchNodeData {
            node_id: source.clone(),
            patch_json: json!({"events":events}).to_string(),
            page_id: None,
        })
    }

    pub fn edit_annotation(
        &mut self,
        source: &NodeId,
        target: &NodeId,
        original: Option<&Link>,
        style: FlowStyle,
    ) -> Option<NodeId> {
        let (id, command) = self.annotation_command(source, target, original, style, None)?;
        let changed = if original.is_some() {
            self.write_link_patch(command)
        } else {
            self.apply(command)
        };
        changed.then_some(id)
    }

    pub fn annotation_command(
        &self,
        source: &NodeId,
        target: &NodeId,
        original: Option<&Link>,
        style: FlowStyle,
        label: Option<&str>,
    ) -> Option<(NodeId, EditorCommand)> {
        if !self.editor_ui.can_edit_prototype_connections()
            || source == target
            || !self.is_editable(source)
            || walkers::find_node(self.active_children(), target).is_none()
        {
            return None;
        }
        let data = serde_json::to_string(&Binding {
            from: source.as_str().into(),
            to: target.as_str().into(),
            style,
        })
        .ok()?;
        if let Some(link) = original {
            let LinkKind::Annotation {
                id,
                style: prior,
                label: prior_label,
            } = &link.kind
            else {
                return None;
            };
            let name = label.unwrap_or(prior_label);
            if &link.source != source
                || !self.is_subtree_unlocked(id)
                || (&link.target == target && *prior == style && prior_label == name)
                || !connections(self.active_children()).contains(link)
            {
                return None;
            }
            return Some((
                id.clone(),
                EditorCommand::PatchNodeData {
                    node_id: id.clone(),
                    patch_json: json!({"explain":data,"name":name}).to_string(),
                    page_id: None,
                },
            ));
        }
        let id = NodeId::new(format!("n{}", self.next_node_id_seed()?));
        let node = serde_json::from_value(json!({"type":"line","id":id.as_str(),"name":label.unwrap_or("Flow"),"visible":false,"role":FLOW_ROLE,"explain":data})).ok()?;
        Some((
            id,
            EditorCommand::InsertAuthoredSubtreePreservingRoots {
                nodes: vec![node],
                parent_id: NodeId::NONE,
                page_id: None,
            },
        ))
    }

    pub fn delete_prototype_selection(&mut self) -> bool {
        let Some(link) = self.editor_ui.prototype.selected.take() else {
            return false;
        };
        if !self.editor_ui.can_edit_prototype_connections()
            || !self
                .editor_ui
                .connection_visibility()
                .shows(link.annotation())
            || !self.selection.is_empty()
            || self.editor_ui.preview.mode
        {
            return false;
        }
        if let LinkKind::Annotation { id, .. } = &link.kind {
            if connections(self.active_children()).contains(&link) && self.is_subtree_unlocked(id) {
                self.commit_history();
                walkers::remove_from_children(self.active_children_mut(), id);
            }
        } else {
            self.edit_jump(&link.source, Some(&link), None);
        }
        true
    }

    pub(crate) fn remove_detached_annotations(&mut self) {
        let mut ids = std::collections::HashSet::new();
        walkers::collect_ids(self.active_children(), &mut ids);
        self.active_children_mut().retain(|node| {
            binding(node).is_none_or(|link| {
                [link.from, link.to]
                    .into_iter()
                    .all(|key| NodeId::new_opt(key).is_some_and(|id| ids.contains(&id)))
            })
        });
    }
}
