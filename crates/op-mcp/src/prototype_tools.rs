use std::collections::{BTreeMap, HashMap};

use jian_ops_schema::node::PenNode;
use op_editor_core::interaction_edit::static_navigation_path;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::prototype::{connections, screens, FlowStyle, Link, LinkKind, FLOW_ROLE};
use op_editor_core::{EditorCommand, EditorState, NodeId};
use serde_json::{json, Value};

use crate::{McpTool, ToolErrorCode, ToolOutcome};
use op_editor_core::prototype::Routing;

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
                editable.insert((link.source.as_str(), link.target.as_str()), link);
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
                    "dashed": style.dashed, "arrow": style.arrow, "executable": false,"routing": link.routing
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
                        .push(json!({"sourceId":id,"trigger":trigger,"action":kind,"index":index,
                            "reason":if kind=="pop" {"history_back"}else{"dynamic_path"},"error":false}));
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
                let current = editable.get(&(id, target));
                let can_edit = writable
                    && !layer.hidden
                    && !layer.locked
                    && !by_id[target].hidden
                    && current.is_some_and(|link| link.editable());
                jumps.push(json!({
                    "sourceId": id, "sourceName": node.base().name, "boardId": layer.root.id_str(),
                    "trigger": trigger, "index": index, "action": kind,
                    "targetId": target, "route": route, "editable": can_edit,"routing":current.map(|link|&link.routing)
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
        let expanded = state.prototype_roots();
        let roots = expanded.as_ref();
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
        let original = if matches!(self.tool, UpsertNote) {
            args.get("annotationId").map(|id| note(id)).transpose()?
        } else {
            None
        };
        let layers = layers(roots);
        let endpoint = |key: &str, fallback: Option<&NodeId>| -> Result<NodeId, String> {
            let id = match fallback {
                Some(previous) if !args.contains_key(key) => previous.as_str(),
                _ => required(args, key)?,
            };
            let layer = layers
                .iter()
                .find(|item| item.node.id_str() == id)
                .ok_or_else(|| format!("Unknown {key} {id} on active page"))?;
            if layer.node.base().role.as_deref() == Some(FLOW_ROLE) {
                return Err(format!(
                    "{key} {id} is a flow annotation, use a design layer"
                ));
            }
            if layer.hidden {
                return Err(format!("{key} {id} is hidden"));
            }
            if key == "sourceId" && layer.locked {
                return Err(format!("{key} {id} is locked"));
            }
            Ok(NodeId::new(id))
        };
        let source = endpoint("sourceId", original.map(|link| &link.source))?;
        let routing = args
            .get("routing")
            .map(|raw| {
                let route: Routing =
                    serde_json::from_str(raw).map_err(|err| format!("routing: {err}"))?;
                if route.via.len() > 16 {
                    return Err("routing.via accepts at most 16 points".into());
                }
                if route.label_offset.is_some() || route.label_position.is_some() {
                    if !matches!(self.tool, UpsertNote) {
                        return Err(
                            "routing.labelOffset and labelPosition apply only to annotations"
                                .into(),
                        );
                    }
                    if route.label_offset.is_some() && route.label_position.is_some() {
                        return Err(
                            "Specify either routing.labelOffset or routing.labelPosition, not both"
                                .into(),
                        );
                    }
                    if route
                        .label_position
                        .is_some_and(|value| !(0.0..=1.).contains(&value))
                    {
                        return Err("routing.labelPosition must be between 0 and 1".into());
                    }
                }
                if !route.valid() {
                    return Err(
                        "routing coordinates must be finite and within ±1000000".to_string()
                    );
                }
                Ok(route)
            })
            .transpose()?;
        if matches!(self.tool, UpsertNote) {
            let target = endpoint("targetId", original.map(|link| &link.target))?;
            if target == source {
                return none("targetId must differ from sourceId");
            }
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
            if let Some(link) = original {
                if let LinkKind::Annotation {
                    id,
                    label: previous,
                    style: old,
                } = &link.kind
                {
                    if !state.is_subtree_unlocked(id) {
                        return none("annotationId is locked");
                    }
                    if link.source == source
                        && link.target == target
                        && *old == style
                        && label.is_none_or(|text| text == previous)
                        && routing.as_ref().is_none_or(|value| value == &link.routing)
                    {
                        return Ok(ToolOutcome::OkJson(
                            json!({"annotationId":id.as_str(),"changed":false}).to_string(),
                        ));
                    }
                }
            }
            let (id, command) = state
                .routed_annotation_command(&source, &target, original, style, label, routing)
                .ok_or("Cannot edit annotation. Check the original source and its parent locks")?;
            return result(command, json!({"annotationId":id.as_str(),"changed":true}));
        }
        let remove = matches!(self.tool, RemoveJump);
        let target = endpoint("targetId", None)?;
        let action = args.get("action").map(String::as_str);
        if !matches!(action, None | Some("push" | "replace")) {
            return none("action must be push or replace");
        }
        if !remove {
            let Some(screen) = roots
                .iter()
                .find(|root| root.id_str() == target.as_str())
                .and_then(|root| root.screen())
            else {
                return none("targetId must identify a top-level screen with a route");
            };
            if roots
                .iter()
                .filter(|root| root.screen() == Some(screen))
                .count()
                != 1
            {
                return none("targetId has a duplicate screen route");
            }
            if layers.iter().any(|layer| {
                layer.node.id_str() == source.as_str() && layer.root.id_str() == target.as_str()
            }) {
                return none("targetId must be outside the source screen");
            }
        }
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
                    .ok_or("No editable jump matches sourceId and previous target. Re-read get_prototype_connections")
            })
            .transpose()?;
        let command = state
            .routed_jump_command(
                &source,
                original,
                (!remove).then_some(&target),
                routing,
                action,
            )
            .ok_or(if original.is_none() {
                "sourceId already has an onTap. Supply previousTargetId for an editable jump"
            } else {
                "Jump unchanged or no longer editable. Re-read get_prototype_connections"
            })?;
        result(
            command,
            json!({"changed":true,"sourceId":source.as_str(),"targetId":target.as_str(),"removed":remove}),
        )
    }
}
