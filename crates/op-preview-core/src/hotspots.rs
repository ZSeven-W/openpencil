use crate::PreviewSession;
use jian_core::gesture::pointer::{MouseButtons, PointerEvent, PointerKind, PointerPhase};
use jian_ops_schema::node::PenNode;
use op_editor_core::PenNodeExt;
use op_editor_ui::layout_scene::{LayoutScene, NodeKind, SceneNode, SceneStroke, SceneStrokeAlign};
use op_editor_ui::{Color, Point2D};

#[cfg(test)]
mod tests;

const CLICK_MS: u64 = 400;
const SLOP: f32 = 6.0;
const FADE_IN: u64 = 120;
const HOLD_END: u64 = FADE_IN + 800;
const END: u64 = HOLD_END + 300;

#[derive(Default)]
pub(crate) struct Hotspots {
    down: Option<PointerEvent>,
    previous: Option<PointerEvent>,
    margin: bool,
    started: Option<u64>,
}

fn nearby(first: &PointerEvent, second: &PointerEvent) -> bool {
    first.id == second.id
        && second.t_ms.saturating_sub(first.t_ms) <= CLICK_MS
        && (first.position.x - second.position.x).hypot(first.position.y - second.position.y)
            <= SLOP
}

impl Hotspots {
    pub(crate) fn cancel_clicks(&mut self) {
        self.down = None;
        self.previous = None;
    }

    pub(crate) fn alpha(&self, now: u64) -> f32 {
        let Some(start) = self.started else {
            return 0.0;
        };
        let elapsed = now.saturating_sub(start);
        if elapsed < FADE_IN {
            elapsed as f32 / FADE_IN as f32
        } else if elapsed < HOLD_END {
            1.0
        } else {
            END.saturating_sub(elapsed) as f32 / (END - HOLD_END) as f32
        }
    }

    pub(crate) fn next_frame(&self, now: u64) -> Option<u64> {
        let start = self.started?;
        let elapsed = now.saturating_sub(start);
        Some(if (FADE_IN..HOLD_END).contains(&elapsed) {
            start + HOLD_END
        } else {
            (now + 16).min(start + END)
        })
    }

    pub(crate) fn advance(&mut self, now: u64) -> bool {
        let Some(start) = self.started else {
            return false;
        };
        if now.saturating_sub(start) >= END {
            self.started = None;
        }
        true
    }
}

impl PreviewSession {
    pub fn press_frame_margin(
        &mut self,
        frame: &crate::device_frame::DeviceFrame,
        screen: Point2D,
        time: u64,
    ) {
        if !frame.frame.contains(screen) || self.debug.is_paused() || self.transition_active() {
            self.hotspots.cancel_clicks();
            return;
        }
        let mut down = PointerEvent::simple_at(
            1,
            PointerPhase::Down,
            jian_core::geometry::point(screen.x, screen.y),
            self.debug.logical_time(time),
        );
        down.kind = PointerKind::Mouse;
        self.track_click(&down, None, true);
    }

    pub fn move_frame_margin(&mut self, screen: Point2D) {
        if self.hotspots.margin
            && self.hotspots.down.as_ref().is_some_and(|down| {
                (screen.x - down.position.x).hypot(screen.y - down.position.y) > SLOP
            })
        {
            self.hotspots.cancel_clicks();
        }
    }

    pub fn release_frame_margin(&mut self, time: u64) -> bool {
        if !self.hotspots.margin || self.debug.is_paused() || self.transition_active() {
            return false;
        }
        let Some(mut event) = self.hotspots.down.clone() else {
            return false;
        };
        event.phase = PointerPhase::Up;
        event.t_ms = self.debug.logical_time(time);
        self.track_click(&event, None, true);
        self.hotspots.started == Some(event.t_ms)
    }

    fn tap_target(&self, schema: &PenNode) -> bool {
        let tap = schema.on_tap().is_some_and(|actions| !actions.is_empty());
        let widget = matches!(
            schema,
            PenNode::Switch(_)
                | PenNode::Checkbox(_)
                | PenNode::Tabs(_)
                | PenNode::Slider(_)
                | PenNode::Select(_)
                | PenNode::RadioGroup(_)
        );
        if !tap && !widget {
            return false;
        }
        let Ok(json) = serde_json::to_value(schema) else {
            return false;
        };
        !self.json_node_disabled(&json, &schema.base().id)
            && !json
                .pointer("/gestures/disabledEvents")
                .and_then(|value| value.as_array())
                .is_some_and(|events| events.iter().any(|event| event == "onTap"))
    }

    fn hit_accepts_click(&self, hit: Option<&str>, include_reserved: bool) -> bool {
        let Some(doc) = self.runtime.document.as_ref() else {
            return false;
        };
        let mut key = hit.and_then(|id| doc.tree.by_id.get(id).copied());
        while let Some(node) = key.and_then(|key| doc.tree.nodes.get(key)) {
            let schema = &node.schema;
            if self.tap_target(schema)
                || (include_reserved
                    && (matches!(
                        schema,
                        PenNode::TextInput(_) | PenNode::TextArea(_) | PenNode::NumberInput(_)
                    ) || schema
                        .events()
                        .and_then(|events| events.on_double_tap.as_ref())
                        .is_some_and(|actions| !actions.is_empty())))
            {
                return true;
            }
            key = node.parent;
        }
        false
    }

    pub fn hovering_hotspot(&self) -> bool {
        !self.reset_seed.presenting
            && !self.transition_active()
            && self.hit_accepts_click(self.interaction.hovered_node(), false)
    }

    pub(crate) fn track_hotspots(&mut self, event: &PointerEvent, hit: Option<&str>) {
        self.track_click(event, hit, false);
    }

    fn track_click(&mut self, event: &PointerEvent, hit: Option<&str>, margin: bool) {
        if self.reset_seed.presenting || event.kind != PointerKind::Mouse {
            return;
        }
        match event.phase {
            PointerPhase::Down => {
                if self.hotspots.margin != margin {
                    self.hotspots.cancel_clicks();
                    self.hotspots.margin = margin;
                }
                if !event.buttons.difference(MouseButtons::LEFT).is_empty()
                    || self.hit_accepts_click(hit, true)
                {
                    self.hotspots.cancel_clicks();
                } else {
                    self.hotspots.down = Some(event.clone());
                }
            }
            PointerPhase::Move => {
                if self
                    .hotspots
                    .down
                    .as_ref()
                    .is_some_and(|down| !nearby(down, event))
                {
                    self.hotspots.cancel_clicks();
                }
            }
            PointerPhase::Up => {
                if !self
                    .hotspots
                    .down
                    .take()
                    .is_some_and(|down| nearby(&down, event))
                    || self.hit_accepts_click(hit, true)
                {
                    self.hotspots.cancel_clicks();
                } else if self
                    .hotspots
                    .previous
                    .take()
                    .is_some_and(|last| nearby(&last, event))
                {
                    self.hotspots.started = Some(event.t_ms);
                } else {
                    self.hotspots.previous = Some(event.clone());
                }
            }
            PointerPhase::Cancel => self.hotspots.cancel_clicks(),
            PointerPhase::Hover => {}
        }
    }

    pub(crate) fn decorate_hotspots(&self, scene: &mut LayoutScene, zoom: f32, alpha: f32) {
        let Some(page) = scene.pages.get_mut(scene.active_page_index) else {
            return;
        };
        self.mark_nodes(&mut page.children, zoom, alpha, false);
    }

    fn mark_nodes(&self, nodes: &mut Vec<SceneNode>, zoom: f32, alpha: f32, tab_panels: bool) {
        let Some(doc) = self.runtime.document.as_ref() else {
            return;
        };
        for index in (0..nodes.len()).rev() {
            let child = &mut nodes[index];
            if child.hidden {
                continue;
            }
            let tabs = child
                .widget
                .as_ref()
                .is_some_and(|widget| widget.kind == "tabs");
            self.mark_nodes(&mut child.children, zoom, alpha, tabs);
            if tab_panels || child.locked {
                continue;
            }
            let Some(node) = doc
                .tree
                .by_id
                .get(&child.id)
                .and_then(|key| doc.tree.nodes.get(*key))
            else {
                continue;
            };
            if !self.tap_target(&node.schema) {
                continue;
            }
            let mut mark = SceneNode::leaf(format!("{}:hotspot", child.id), NodeKind::Rect);
            mark.bounds = child.bounds;
            mark.rotation = child.rotation;
            mark.corner_radius = child.corner_radius;
            mark.corner_radii = child.corner_radii;
            let stroke = |color, width, align| {
                Some(SceneStroke {
                    color,
                    width: width / zoom.max(0.01),
                    sides: None,
                    align,
                })
            };
            let mut halo = mark.clone();
            halo.id.push_str(":halo");
            halo.stroke = stroke(
                Color::rgba_u8(0, 170, 255, alpha * 0.24),
                7.0,
                SceneStrokeAlign::Outside,
            );
            let mut ring = mark.clone();
            ring.id.push_str(":ring");
            ring.stroke = stroke(
                Color::rgba_u8(0, 144, 255, alpha),
                3.0,
                SceneStrokeAlign::Outside,
            );
            mark.fill = Some(Color::rgba_u8(40, 190, 255, alpha * 0.14));
            mark.stroke = stroke(
                Color::rgba_u8(255, 255, 255, alpha),
                1.5,
                SceneStrokeAlign::Inside,
            );
            nodes.splice(index..index, [mark, ring, halo]);
        }
    }
}
