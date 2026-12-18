use super::*;
use crate::ref_resolve::{resolve_refs_for_canvas_roots, roots_have_refs};
use std::borrow::Cow;

pub(super) const ROUTING: &str = "openpencil.routing.v1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    #[default]
    Auto,
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Routing {
    pub source_anchor: Anchor,
    pub target_anchor: Anchor,
    pub via: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_offset: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_position: Option<f32>,
}

impl Routing {
    pub fn custom_curve(&self) -> bool {
        !self.via.is_empty()
            || self.source_anchor != Anchor::Auto
            || self.target_anchor != Anchor::Auto
    }

    pub fn automatic(&self) -> bool {
        self == &Self::default()
    }
    pub fn valid(&self) -> bool {
        self.via.len() <= 16
            && self.label_position.is_none_or(|position| {
                self.label_offset.is_none() && (0.0..=1.0).contains(&position)
            })
            && self
                .via
                .iter()
                .chain(&self.label_offset)
                .flatten()
                .all(|value| value.is_finite() && value.abs() <= 1_000_000.)
    }
}

pub(super) fn set_route(
    handlers: &mut serde_json::Map<String, Value>,
    trigger: &str,
    routing: Option<Routing>,
) {
    if let Some(route) = routing.filter(|route| !route.automatic()) {
        let routes = handlers.entry(ROUTING).or_insert_with(|| json!({}));
        if let Some(entries) = routes.as_object_mut() {
            entries.insert(trigger.into(), json!(route));
        }
    } else if let Some(entries) = handlers.get_mut(ROUTING).and_then(Value::as_object_mut) {
        entries.remove(trigger);
        if entries.is_empty() {
            handlers.remove(ROUTING);
        }
    }
}

impl EditorState {
    pub fn prototype_roots(&self) -> Cow<'_, [PenNode]> {
        let roots = self.active_children();
        if roots_have_refs(roots) {
            Cow::Owned(resolve_refs_for_canvas_roots(roots, &self.doc))
        } else {
            Cow::Borrowed(roots)
        }
    }

    pub fn prototype_owner(&self, id: &NodeId) -> Option<(NodeId, Option<String>)> {
        let roots = self.active_children();
        if walkers::find_node(roots, id).is_some() {
            return Some((id.clone(), None));
        }
        for (index, _) in id.as_str().rmatch_indices("__") {
            if index == 0 {
                continue;
            }
            let owner = NodeId::new(&id.as_str()[..index]);
            if matches!(walkers::find_node(roots, &owner), Some(PenNode::Ref(_))) {
                return Some((owner, Some(id.as_str()[index + 2..].to_owned())));
            }
        }
        None
    }

    pub fn remove_connection_waypoint(&mut self, link: &Link, index: usize) -> Option<Link> {
        if index >= link.routing.via.len() || !link.editable() {
            return None;
        }
        let mut updated = link.clone();
        updated.routing.via.remove(index);
        self.adjust_connection(link, updated.routing.clone())
            .then_some(updated)
    }

    pub fn adjust_connection(&mut self, link: &Link, routing: Routing) -> bool {
        if !routing.valid() {
            return false;
        }
        let command = match &link.kind {
            LinkKind::Annotation { style, .. } => self
                .routed_annotation_command(
                    &link.source,
                    &link.target,
                    Some(link),
                    *style,
                    None,
                    Some(routing),
                )
                .map(|(_, command)| command),
            LinkKind::Jump { .. } => self.routed_jump_command(
                &link.source,
                Some(link),
                Some(&link.target),
                Some(routing),
                None,
            ),
        };
        command.is_some_and(|command| self.write_link_patch(command))
    }
}
