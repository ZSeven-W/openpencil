//! The scene the canvas paints this frame when it differs from the layout
//! scene: mid layout transition, and at the motion timeline's playhead.
//!
//! While the timeline shows a clip, the canvas paints the projected screen
//! as it looks under the playhead: the clip is sampled with the same track
//! sampler Preview runs and applied through `jian-scene`'s motion adapter.
//! Only the scope root's subtree animates; the document is never written,
//! so closing the panel restores the plain paint and exports stay static.
//! Both hosts call [`canvas_paint_scene`] instead of building it inline.

use crate::layout_scene::{LayoutScene, SceneFillLayer, SceneNode, SceneShader};
use crate::widgets::canvas_layout_transition::CanvasLayoutTransition;
use crate::widgets::host_canvas_geometry::motion_timeline_shown;
use crate::widgets::{CanvasNodeDragOverlay, CanvasViewport, PaintCx, Widget};
use crate::{Rect, RenderBackend};
use jian_core::motion::{Clip, MotionOverrides};
use jian_scene::layout_scene_motion::apply_motion_overrides;
use op_editor_core::EditorState;

/// `None` when the canvas paints `base` as it is.
pub fn canvas_paint_scene(
    state: &EditorState,
    base: &LayoutScene,
    transition: Option<&CanvasLayoutTransition>,
    now_ms: u64,
) -> Option<LayoutScene> {
    let mut scene = transition
        .filter(|transition| transition.is_active(now_ms))
        .map(|transition| {
            let mut scene = base.clone();
            transition.apply_to_scene(&mut scene, now_ms);
            scene
        });
    let overrides = motion_playhead_overrides(state, scene.as_ref().unwrap_or(base));
    if !overrides.is_empty() {
        apply_motion_overrides(scene.get_or_insert_with(|| base.clone()), &overrides);
    }
    if motion_timeline_shown(state) {
        if let Some(scope) = state.motion_timeline_scope() {
            use op_editor_core::pen_node_ext::PenNodeExt;
            let id = scope.id_str();
            let has_shader = base
                .active_page()
                .and_then(|page| page.find(id))
                .is_some_and(has_animated_shader);
            if has_shader {
                let sampled = scene.get_or_insert_with(|| base.clone());
                let time = state.editor_ui.motion_timeline.playhead_ms.max(0.0) as f32 / 1000.0;
                let index = sampled.active_page_index;
                if let Some(page) = sampled.pages.get_mut(index) {
                    stamp_scope(&mut page.children, id, time);
                }
            }
        }
    }
    scene
}

/// Paints the editing canvas into `canvas_rect`: the frame's scene from
/// [`canvas_paint_scene`] (or `layout_scene` as it is) through a
/// [`CanvasViewport`]. Both hosts' normal paint path calls this.
///
/// Gestures paint at full quality (shadows and blurs stay on), so no frame
/// ever swaps from degraded to sharp when a pan, zoom or drag ends;
/// `CanvasViewport::fast_interaction` stays off.
#[allow(clippy::too_many_arguments)]
pub fn paint_editor_canvas(
    state: &EditorState,
    layout_scene: &LayoutScene,
    transition: Option<&CanvasLayoutTransition>,
    now_ms: u64,
    node_drag_active: bool,
    node_drag_overlay: Option<CanvasNodeDragOverlay>,
    backend: &mut dyn RenderBackend,
    canvas_rect: Rect,
) {
    paint_editor_canvas_with_pan_layer(
        state,
        layout_scene,
        transition,
        now_ms,
        node_drag_active,
        node_drag_overlay,
        backend,
        canvas_rect,
        None,
    );
}

/// [`paint_editor_canvas`] offering the canvas a retained pan layer for its
/// document pass (see [`crate::widgets::canvas_pan_layer`]).
#[allow(clippy::too_many_arguments)]
pub fn paint_editor_canvas_with_pan_layer(
    state: &EditorState,
    layout_scene: &LayoutScene,
    transition: Option<&CanvasLayoutTransition>,
    now_ms: u64,
    node_drag_active: bool,
    node_drag_overlay: Option<CanvasNodeDragOverlay>,
    backend: &mut dyn RenderBackend,
    canvas_rect: Rect,
    pan_layer: Option<crate::widgets::canvas_pan_layer::CanvasPanLayer>,
) {
    let transition_scene = canvas_paint_scene(state, layout_scene, transition, now_ms);
    let canvas_scene = transition_scene.as_ref().unwrap_or(layout_scene);
    let mut canvas = CanvasViewport::from_editor(state, canvas_scene);
    canvas.now_ms = now_ms;
    canvas.set_node_drag_active(node_drag_active);
    canvas.set_node_drag_overlay(node_drag_overlay);
    canvas.pan_layer = pan_layer;
    let mut cx = PaintCx { backend };
    canvas.paint(&mut cx, canvas_rect);
    if state.editor_ui.show_prototype_connections
        && !state.editor_ui.preview.mode
        && !state.editor_ui.workspace.visible
        && !state.editor_ui.works_reader_visible()
    {
        super::canvas_prototype_connections::paint(
            &mut cx,
            state.active_children(),
            &canvas,
            canvas_rect,
        );
    }
}

fn has_animated_shader(node: &SceneNode) -> bool {
    node.shader
        .as_ref()
        .is_some_and(|s| crate::shader_clock::declares_time_uniform(&s.sksl))
        || node.fill_layers.iter().any(|layer| {
            matches!(layer, SceneFillLayer::Shader { shader, .. }
            if crate::shader_clock::declares_time_uniform(&shader.sksl))
        })
        || node.children.iter().any(has_animated_shader)
}

fn stamp_scope(nodes: &mut [SceneNode], id: &str, time: f32) -> bool {
    for node in nodes {
        if node.id == id {
            stamp_subtree(node, time);
            return true;
        }
        if stamp_scope(&mut node.children, id, time) {
            return true;
        }
    }
    false
}

fn stamp_subtree(node: &mut SceneNode, time: f32) {
    if let Some(shader) = &mut node.shader {
        stamp_shader(shader, time);
    }
    for layer in &mut node.fill_layers {
        if let SceneFillLayer::Shader { shader, .. } = layer {
            stamp_shader(shader, time);
        }
    }
    for child in &mut node.children {
        stamp_subtree(child, time);
    }
}

fn stamp_shader(shader: &mut SceneShader, time: f32) {
    if crate::shader_clock::declares_time_uniform(&shader.sksl) {
        shader.sample_time = Some(time);
    }
}

/// The timeline's clip sampled at the playhead against `view`: empty when
/// the panel is hidden, has no clip, or the clip leaves every value at
/// its base.
pub fn motion_playhead_overrides(state: &EditorState, view: &LayoutScene) -> MotionOverrides {
    if !motion_timeline_shown(state) {
        return MotionOverrides::new();
    }
    let (Some(root), Some(trigger)) = (
        state.motion_timeline_scope(),
        state.editor_ui.motion_timeline.clip_trigger(),
    ) else {
        return MotionOverrides::new();
    };
    let playhead = state.editor_ui.motion_timeline.playhead_ms.max(0.0).round() as u64;
    Clip::build(root, &trigger).sample(playhead, view)
}

/// Whether the canvas changes every frame on its own: the timeline is
/// playing. Hosts keep frames coming and blit caches stand aside.
pub fn motion_timeline_playing(state: &EditorState) -> bool {
    motion_timeline_shown(state) && state.editor_ui.motion_timeline.playing
}

#[cfg(test)]
#[path = "canvas_paint_scene_tests.rs"]
mod tests;
