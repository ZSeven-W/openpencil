use std::collections::{BTreeMap, HashMap};

use jian_ops_schema::node::PenNode;
use op_editor_core::interaction_edit::static_navigation_path;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::prototype::{connections, screens, FlowStyle, Link, LinkKind, FLOW_ROLE};
use op_editor_core::{EditorCommand, EditorState, NodeId};
use serde_json::{json, Value};

use crate::{McpTool, ToolErrorCode, ToolOutcome};

#[cfg(test)]
mod tests;

type Args = BTreeMap<String, String>;

#[derive(Clone, Copy)]
pub enum PrototypeTool {
    Get,
    Validate,
    SetJump,
    RemoveJump,
    UpsertNote,
    RemoveNote,
}

impl PrototypeTool {
    pub const ALL: [Self; 6] = [
        Self::Get,
        Self::Validate,
        Self::SetJump,
        Self::RemoveJump,
        Self::UpsertNote,
        Self::RemoveNote,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Get => "get_prototype_connections",
            Self::Validate => "validate_prototype",
            Self::SetJump => "set_prototype_connection",
            Self::RemoveJump => "remove_prototype_connection",
            Self::UpsertNote => "upsert_flow_annotation",
            Self::RemoveNote => "remove_flow_annotation",
        }
    }

    pub fn snapshot(self, state: &EditorState) -> impl McpTool {
        Snapshot {
            tool: self,
            state: state.clone(),
        }
    }
}

struct Snapshot {
    tool: PrototypeTool,
    state: EditorState,
}

impl McpTool for Snapshot {
    fn name(&self) -> &str {
        self.tool.name()
    }

    fn call(&self, args: &Args) -> ToolOutcome {
        self.execute(args)
            .unwrap_or_else(|message| ToolOutcome::Err(ToolErrorCode::InvalidArgument, message))
    }
}

fn required<'a>(args: &'a Args, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{key} is required"))
}

fn flag(args: &Args, key: &str, default: bool) -> Result<bool, String> {
    args.get(key).map_or(Ok(default), |value| {
        value
            .parse()
            .map_err(|_| format!("{key} must be a boolean"))
    })
}

struct Layer<'a> {
    node: &'a PenNode,
    root: &'a PenNode,
    hidden: bool,
    locked: bool,
}

fn layers(roots: &[PenNode]) -> Vec<Layer<'_>> {
    let mut result = Vec::new();
    let mut stack: Vec<_> = roots
        .iter()
        .rev()
        .map(|root| (root, root, false, false))
        .collect();
    while let Some((node, root, hidden, locked)) = stack.pop() {
        let hidden = hidden || node.base().visible == Some(false);
        let locked = locked || node.base().locked == Some(true);
        if let Some(children) = node.children() {
            stack.extend(
                children
                    .iter()
                    .rev()
                    .map(|child| (child, root, hidden, locked)),
            );
        }
        result.push(Layer {
            node,
            root,
            hidden,
            locked,
        });
    }
    result
}

fn inspect(roots: &[PenNode], links: &[Link], validate_only: bool, writable: bool) -> Value {
    let layers = layers(roots);
    let by_id: HashMap<_, _> = layers
        .iter()
        .map(|layer| (layer.node.id_str(), layer))
        .collect();
    let routes = screens(roots);
    let mut boards = Vec::new();
    let mut jumps = Vec::new();
    let mut notes = Vec::new();
    let mut issues = Vec::new();
    let mut unresolved = Vec::new();
    let mut annotations = HashMap::new();
    let mut editable = HashMap::new();
    for link in links {
        match &link.kind {
            LinkKind::Annotation { id, .. } => {
                annotations.insert(id.as_str(), link);
            }
            LinkKind::Jump { .. } => {
                editable.insert(
                    (link.source.as_str(), link.target.as_str()),
                    link.editable(),
                );
            }
        }
    }
    for root in roots {
        if let Some(route) = root.screen() {
            boards.push(json!({"id":root.id_str(),"name":root.base().name,"route":route}));
            if route.is_empty() || routes.get(route) == Some(&None) {
                let code = if route.is_empty() {
                    "empty_route"
                } else {
                    "duplicate_route"
                };
                issues.push(json!({"code":code,"nodeId":root.id_str(),"route":route}));
            }
        }
    }
    for layer in &layers {
        let node = layer.node;
        let id = node.id_str();
        if node.base().role.as_deref() == Some(FLOW_ROLE) {
            let Some(link) = annotations.get(id) else {
                issues.push(json!({"code":"invalid_annotation","nodeId":id}));
                continue;
            };
            if let LinkKind::Annotation { label, style, .. } = &link.kind {
                let from = link.source.as_str();
                let to = link.target.as_str();
                for endpoint in [from, to] {
                    if from == to
                        || by_id
                            .get(endpoint)
                            .is_none_or(|item| item.node.base().role.as_deref() == Some(FLOW_ROLE))
                    {
                        issues.push(
                            json!({"code":"invalid_endpoint","nodeId":id,"endpointId":endpoint}),
                        );
                        if from == to {
                            break;
                        }
                    }
                }
                let describe = |key: &str| {
                    by_id.get(key).map(
                        |item| json!({"name":item.node.base().name,"boardId":item.root.id_str()}),
                    )
                };
                notes.push(json!({
                    "annotationId": id, "sourceId": from, "targetId": to,
                    "source": describe(from), "target": describe(to), "label": label,
                    "dashed": style.dashed, "arrow": style.arrow, "executable": false
                }));
            }
            continue;
        }
        let Some(events) = node.events() else {
            continue;
        };
        let Ok(Value::Object(handlers)) = serde_json::to_value(events) else {
            continue;
        };
        for (trigger, actions) in handlers {
            let Some(actions) = actions.as_array() else {
                continue;
            };
            for (index, action) in actions.iter().enumerate() {
                let Some(kind) = ["push", "replace", "pop"]
                    .into_iter()
                    .find(|key| action.get(*key).is_some())
                else {
                    continue;
                };
                let Some(route) = static_navigation_path(action) else {
                    unresolved
                        .push(json!({"sourceId":id,"trigger":trigger,"action":kind,"index":index}));
                    continue;
                };
                let Some(&Some(target)) = routes.get(route.as_str()) else {
                    let code = if routes.contains_key(route.as_str()) {
                        "ambiguous_target"
                    } else {
                        "missing_target"
                    };
                    issues.push(json!({
                        "code": code, "sourceId": id, "trigger": trigger, "route": route
                    }));
                    continue;
                };
                if by_id[target].hidden {
                    issues.push(json!({"code":"hidden_target","sourceId":id,"targetId":target}));
                }
                let can_edit = writable
                    && !layer.hidden
                    && !layer.locked
                    && !by_id[target].hidden
                    && editable.get(&(id, target)) == Some(&true);
                jumps.push(json!({
                    "sourceId": id, "sourceName": node.base().name, "boardId": layer.root.id_str(),
                    "trigger": trigger, "index": index, "action": kind,
                    "targetId": target, "route": route, "editable": can_edit
                }));
            }
        }
    }
    let mut result = json!({"valid":issues.is_empty(),"issues":issues,"unresolved":unresolved});
    if !validate_only {
        result["screens"] = Value::Array(boards);
        result["connections"] = Value::Array(jumps);
        result["annotations"] = Value::Array(notes);
    }
    result
}

impl Snapshot {
    fn execute(&self, args: &Args) -> Result<ToolOutcome, String> {
        use PrototypeTool::*;
        let state = &self.state;
        let roots = state.active_children();
        let links = connections(roots);
        let none = |reason: &str| Err(reason.to_owned());
        let writable =
            state.editor_ui.can_edit_prototype_connections() && !state.editor_ui.preview.mode;
        if matches!(self.tool, Get | Validate) {
            return Ok(ToolOutcome::OkJson(
                inspect(roots, &links, matches!(self.tool, Validate), writable).to_string(),
            ));
        }
        if !writable {
            return none("Prototype editing is unavailable in read-only or preview mode");
        }
        let result = |command: EditorCommand, data: Value| {
            Ok(ToolOutcome::OkJsonWithCommand(data.to_string(), command))
        };
        let note = |id: &str| {
            links.iter().find(|link| {
                matches!(&link.kind, LinkKind::Annotation { id: existing, .. } if existing.as_str() == id)
            }).ok_or_else(|| format!("Unknown annotation {id}"))
        };
        if matches!(self.tool, RemoveNote) {
            let id = required(args, "annotationId")?;
            note(id)?;
            let node_id = NodeId::new(id);
            if !state.is_subtree_unlocked(&node_id) {
                return none("Annotation is locked");
            }
            return result(
                EditorCommand::DeleteNode {
                    node_id,
                    page_id: None,
                },
                json!({"removed":true,"annotationId":id}),
            );
        }
        let layers = layers(roots);
        let endpoint = |key: &str| -> Result<NodeId, String> {
            let id = required(args, key)?;
            let layer = layers
                .iter()
                .find(|item| item.node.id_str() == id)
                .ok_or_else(|| format!("Unknown {key} {id} on active page"))?;
            if layer.hidden
                || (key == "sourceId" && layer.locked)
                || layer.node.base().role.as_deref() == Some(FLOW_ROLE)
            {
                return Err(format!("Invalid, hidden or locked {key} {id}"));
            }
            Ok(NodeId::new(id))
        };
        let source = endpoint("sourceId")?;
        if matches!(self.tool, UpsertNote) {
            let target = endpoint("targetId")?;
            let original = args.get("annotationId").map(|id| note(id)).transpose()?;
            let mut style = FlowStyle {
                dashed: true,
                arrow: false,
            };
            let label = match original.map(|link| &link.kind) {
                Some(LinkKind::Annotation {
                    style: previous, ..
                }) => {
                    style = *previous;
                    args.get("label")
                        .map(|_| required(args, "label"))
                        .transpose()?
                }
                _ => Some(required(args, "label")?),
            };
            style.dashed = flag(args, "dashed", style.dashed)?;
            style.arrow = flag(args, "arrow", style.arrow)?;
            let (id, command) = state
                .annotation_command(&source, &target, original, style, label)
                .ok_or("Check annotation source, endpoints, locks or unchanged values")?;
            return result(command, json!({"annotationId":id.as_str(),"changed":true}));
        }
        let remove = matches!(self.tool, RemoveJump);
        let target = endpoint("targetId")?;
        let prior = if remove {
            Some(target.as_str())
        } else {
            args.get("previousTargetId").map(String::as_str)
        };
        let original = prior
            .map(|id| {
                links
                    .iter()
                    .find(|link| {
                        !link.annotation()
                            && link.source == source
                            && link.target.as_str() == id
                            && link.editable()
                    })
                    .ok_or("Stale, ambiguous or chained jump. Re-read get_prototype_connections")
            })
            .transpose()?;
        let command = state
            .jump_command(&source, original, (!remove).then_some(&target))
            .ok_or("Check target screen, route uniqueness, existing onTap and unchanged values")?;
        result(
            command,
            json!({"changed":true,"sourceId":source.as_str(),"targetId":target.as_str(),"removed":remove}),
        )
    }
}
