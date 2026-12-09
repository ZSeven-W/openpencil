//! Selection overlay + fill/stroke node-paint helpers split out
//! of `canvas_viewport.rs` to keep that file under the 800-line
//! ceiling.

pub(super) use super::canvas_text_wrap::{wrap_text_in_family, WrapFont};
use crate::layout_scene::{SceneGradient, SceneNode, SceneShader, SceneStrokeAlign};
use crate::theme::Theme;
use crate::widgets::PaintCx;
use crate::{Color, Density, Point2D, Rect};
use jian_core::render::op_angle_to_screen_deg;

/// Resolve the selection handle hit-test radius from `jian_kit::Density`
/// (`22.0px` on `Density::Touch`, `8.0px` on desktop/compact).
pub const fn selection_handle_hit_radius(density: Density) -> f32 {
    density.to_jian_kit_density().canvas_handle_radius()
}

/// Paint a 1 px primary-tinted outline around `world_rect` plus
/// 8 handle anchors sized for the active [`Density`].
pub fn paint_selection_overlay_for_density(
    cx: &mut PaintCx<'_>,
    world_rect: Rect,
    theme: &Theme,
    is_container: bool,
    show_handles: bool,
    density: Density,
) {
    let handle_size = if matches!(density.to_jian_kit_density(), jian_kit::Density::Touch) {
        (jian_kit::TOUCH_HANDLE_RADIUS_PX * 0.5).max(11.0)
    } else {
        7.0
    };
    paint_selection_overlay_with_handle_size(
        cx,
        world_rect,
        theme,
        is_container,
        show_handles,
        handle_size,
    );
}

// The legacy `paint_pen_rubber_band` (node-stroke-colored straight
// line) was retired in favor of `canvas_path_overlay.rs`, which ports
// the TS pen preview verbatim (dashed selection-blue rubber band +
// anchor/handle dots).

/// Paint a 1 px primary-tinted outline around `world_rect` plus
/// 8 handle anchors. Container selections paint with a softened
/// outline alpha so child content stays visually dominant. When
/// `show_handles` is false the outline paints without the 8 grab
/// dots — used for multi-select where only one bounding box per
/// node is shown (Figma parity; handles only on single-select).
pub fn paint_selection_overlay(
    cx: &mut PaintCx<'_>,
    world_rect: Rect,
    theme: &Theme,
    is_container: bool,
    show_handles: bool,
) {
    paint_selection_overlay_with_handle_size(
        cx,
        world_rect,
        theme,
        is_container,
        show_handles,
        7.0,
    );
}

fn paint_selection_overlay_with_handle_size(
    cx: &mut PaintCx<'_>,
    world_rect: Rect,
    theme: &Theme,
    is_container: bool,
    show_handles: bool,
    handle_size: f32,
) {
    // Outline — draw as 4 individual stroke_line calls so the
    // skia AA path runs (stroke_rect goes through jian which
    // doesn't enable AA by default).
    let left = world_rect.origin.x;
    let right = world_rect.origin.x + world_rect.size.x;
    let top = world_rect.origin.y;
    let bottom = world_rect.origin.y + world_rect.size.y;
    let stroke_w = 1.0;
    let outline_color = if is_container {
        crate::Color {
            r: theme.primary.r,
            g: theme.primary.g,
            b: theme.primary.b,
            a: theme.primary.a * 0.55,
        }
    } else {
        theme.primary
    };
    cx.backend.stroke_line(
        Point2D::new(left, top),
        Point2D::new(right, top),
        outline_color,
        stroke_w,
    );
    cx.backend.stroke_line(
        Point2D::new(right, top),
        Point2D::new(right, bottom),
        outline_color,
        stroke_w,
    );
    cx.backend.stroke_line(
        Point2D::new(right, bottom),
        Point2D::new(left, bottom),
        outline_color,
        stroke_w,
    );
    cx.backend.stroke_line(
        Point2D::new(left, bottom),
        Point2D::new(left, top),
        outline_color,
        stroke_w,
    );

    if !show_handles {
        return;
    }

    // 8 handle anchors.
    let mid_x = world_rect.origin.x + world_rect.size.x / 2.0;
    let mid_y = world_rect.origin.y + world_rect.size.y / 2.0;
    let anchors = [
        (left, top),
        (mid_x, top),
        (right, top),
        (right, mid_y),
        (right, bottom),
        (mid_x, bottom),
        (left, bottom),
        (left, mid_y),
    ];

    let half = handle_size / 2.0;
    let radius = 1.0;
    let bg = crate::Color::WHITE;
    for (x, y) in anchors {
        let rect = Rect {
            origin: Point2D::new(x - half, y - half),
            size: Point2D::new(handle_size, handle_size),
        };
        cx.backend.fill_round_rect(rect, radius, bg);
        cx.backend
            .stroke_round_rect(rect, radius, theme.primary, 1.0);
    }
}

/// Paint a node's fill rect followed by its stroke rect. Stroke
/// width is scaled by `zoom` so it stays visually constant under
/// canvas zoom. Effective `fill` is passed explicitly — the scene's
/// `SceneNode.fill` is already `$ref`-resolved by the layout-scene
/// builder, so the caller forwards it straight through.
pub fn paint_fill_then_stroke(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    world_rect: Rect,
    zoom: f32,
    fill: Option<crate::Color>,
) {
    paint_node_fill(cx, node, world_rect, zoom, fill);
    paint_node_stroke(cx, node, world_rect, zoom);
}

/// Paint only a node's fill. Recursing containers use this before their
/// children, then overlay the outline after the child clip is restored.
pub(crate) fn paint_node_fill(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    world_rect: Rect,
    zoom: f32,
    fill: Option<crate::Color>,
) {
    let r = node.corner_radius * zoom;
    let use_round = r > 0.5;
    let per_corner = scaled_non_uniform_corner_radii(node, zoom);
    // A native SkSL shader fill wins over everything (gradient / solid)
    // when present. Gradients in turn win over solid `fill`. The scene
    // builder leaves the first stop's / fallback colour in `fill` for
    // paint paths that don't grok the richer body, so the shader / gradient
    // body is the more faithful representation here.
    if let Some(shader) = node.shader.as_ref() {
        paint_shader_rect(
            cx,
            shader,
            world_rect,
            if use_round { r } else { 0.0 },
            per_corner,
        );
    } else if let Some(gradient) = node.gradient.as_ref() {
        paint_gradient_rect(
            cx,
            gradient,
            world_rect,
            if use_round { r } else { 0.0 },
            per_corner,
        );
    } else if let Some(fill) = fill {
        if use_round {
            if let Some(radii) = per_corner {
                cx.backend
                    .fill_round_rect_per_corner(world_rect, radii, fill);
            } else {
                cx.backend.fill_round_rect(world_rect, r, fill);
            }
        } else {
            cx.backend.fill_rect(world_rect, fill);
        }
    }
}

/// Paint only a node's stroke. Layered-fill nodes use this after painting all
/// background layers so the outline lands exactly once above the stack.
pub(crate) fn paint_node_stroke(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    world_rect: Rect,
    zoom: f32,
) {
    let r = node.corner_radius * zoom;
    let use_round = r > 0.5;
    let per_corner = scaled_non_uniform_corner_radii(node, zoom);
    if let Some(stroke) = node.stroke {
        if let Some(sides) = stroke
            .sides
            .filter(|sides| !stroke_sides_are_uniform(*sides))
        {
            paint_sided_rect_stroke(cx, world_rect, stroke.color, sides, zoom);
        } else {
            let w = stroke.width * zoom;
            let (rect, r) = align_stroke_rect(world_rect, r, w, stroke.align);
            if use_round {
                if let Some(radii) = per_corner {
                    cx.backend.stroke_round_rect_per_corner(
                        rect,
                        align_corner_radii(radii, w, stroke.align),
                        stroke.color,
                        w,
                    );
                } else {
                    cx.backend.stroke_round_rect(rect, r, stroke.color, w);
                }
            } else {
                cx.backend.stroke_rect(rect, stroke.color, w);
            }
        }
    }
}

pub(crate) fn scaled_non_uniform_corner_radii(node: &SceneNode, zoom: f32) -> Option<[f32; 4]> {
    node.corner_radii
        .map(|radii| radii.map(|value| value * zoom))
        .filter(|radii| {
            radii
                .iter()
                .skip(1)
                .any(|radius| (*radius - radii[0]).abs() > f32::EPSILON)
        })
}

fn align_corner_radii(radii: [f32; 4], width: f32, align: SceneStrokeAlign) -> [f32; 4] {
    let half = width / 2.0;
    match align {
        SceneStrokeAlign::Center => radii,
        SceneStrokeAlign::Inside => radii.map(|radius| (radius - half).max(0.0)),
        SceneStrokeAlign::Outside => {
            radii.map(|radius| if radius > 0.0 { radius + half } else { 0.0 })
        }
    }
}

/// Backends stroke centered on the rect path; INSIDE / OUTSIDE
/// alignment shifts the path by half a width so the painted band
/// lands inside / outside the node edge (Figma defaults to INSIDE).
/// The corner radius follows the shifted path.
pub fn align_stroke_rect(
    rect: Rect,
    radius: f32,
    width: f32,
    align: SceneStrokeAlign,
) -> (Rect, f32) {
    let half = width / 2.0;
    match align {
        SceneStrokeAlign::Center => (rect, radius),
        SceneStrokeAlign::Inside => (
            Rect::xywh(
                rect.origin.x + half,
                rect.origin.y + half,
                (rect.size.x - width).max(0.0),
                (rect.size.y - width).max(0.0),
            ),
            (radius - half).max(0.0),
        ),
        SceneStrokeAlign::Outside => (
            Rect::xywh(
                rect.origin.x - half,
                rect.origin.y - half,
                rect.size.x + width,
                rect.size.y + width,
            ),
            if radius > 0.0 { radius + half } else { 0.0 },
        ),
    }
}

fn stroke_sides_are_uniform(sides: [f32; 4]) -> bool {
    sides
        .iter()
        .all(|side| (*side - sides[0]).abs() < f32::EPSILON)
}

fn paint_sided_rect_stroke(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    color: crate::Color,
    sides: [f32; 4],
    zoom: f32,
) {
    let x0 = rect.origin.x;
    let y0 = rect.origin.y;
    let x1 = rect.origin.x + rect.size.x;
    let y1 = rect.origin.y + rect.size.y;
    let [top, right, bottom, left] = sides;
    if top > 0.0 {
        let width = top * zoom;
        cx.backend.stroke_line(
            Point2D::new(x0, y0 + width / 2.0),
            Point2D::new(x1, y0 + width / 2.0),
            color,
            width,
        );
    }
    if right > 0.0 {
        let width = right * zoom;
        cx.backend.stroke_line(
            Point2D::new(x1 - width / 2.0, y0),
            Point2D::new(x1 - width / 2.0, y1),
            color,
            width,
        );
    }
    if bottom > 0.0 {
        let width = bottom * zoom;
        cx.backend.stroke_line(
            Point2D::new(x0, y1 - width / 2.0),
            Point2D::new(x1, y1 - width / 2.0),
            color,
            width,
        );
    }
    if left > 0.0 {
        let width = left * zoom;
        cx.backend.stroke_line(
            Point2D::new(x0 + width / 2.0, y0),
            Point2D::new(x0 + width / 2.0, y1),
            color,
            width,
        );
    }
}

/// Dispatch a [`SceneGradient`] onto the right `RenderBackend`
/// gradient method. Stops are flattened into `(offset, Color)` pairs
/// because the trait stays free of scene-specific types. A linear
/// gradient's canonical `.op` angle (0° = bottom→top, 90° =
/// left→right) is converted to the backend's screen angle here, the
/// same projection SVG / PDF / PPTX export apply.
pub(crate) fn paint_gradient_rect(
    cx: &mut PaintCx<'_>,
    gradient: &SceneGradient,
    rect: Rect,
    corner_radius: f32,
    corner_radii: Option<[f32; 4]>,
) {
    match gradient {
        SceneGradient::Linear {
            angle_deg,
            opacity,
            stops,
        } => {
            let flat: Vec<(f32, Color)> = stops.iter().map(|s| (s.offset, s.color)).collect();
            let screen_angle = op_angle_to_screen_deg(*angle_deg);
            if let Some(radii) = corner_radii {
                cx.backend.fill_round_rect_linear_gradient_per_corner(
                    rect,
                    radii,
                    &flat,
                    screen_angle,
                    *opacity,
                );
            } else {
                cx.backend.fill_round_rect_linear_gradient(
                    rect,
                    corner_radius,
                    &flat,
                    screen_angle,
                    *opacity,
                );
            }
        }
        SceneGradient::Radial {
            cx: gx,
            cy,
            radius,
            opacity,
            stops,
        } => {
            let flat: Vec<(f32, Color)> = stops.iter().map(|s| (s.offset, s.color)).collect();
            if let Some(radii) = corner_radii {
                cx.backend.fill_round_rect_radial_gradient_per_corner(
                    rect, radii, &flat, *gx, *cy, *radius, *opacity,
                );
            } else {
                cx.backend.fill_round_rect_radial_gradient(
                    rect,
                    corner_radius,
                    &flat,
                    *gx,
                    *cy,
                    *radius,
                    *opacity,
                );
            }
        }
        SceneGradient::Mesh {
            rows,
            cols,
            colors,
            opacity,
        } => {
            if let Some(radii) = corner_radii {
                cx.backend.fill_round_rect_mesh_gradient_per_corner(
                    rect, radii, *rows, *cols, colors, *opacity,
                );
            } else {
                cx.backend.fill_round_rect_mesh_gradient(
                    rect,
                    corner_radius,
                    *rows,
                    *cols,
                    colors,
                    *opacity,
                );
            }
        }
    }
}

/// Dispatch a [`SceneShader`] onto the `RenderBackend` shader method.
/// Uniforms are flattened into `(name, values)` slices because the
/// backend trait stays free of scene-specific types. Native Skia and the
/// CanvasKit web host run the program; other backends paint `fallback` solid.
pub(crate) fn paint_shader_rect(
    cx: &mut PaintCx<'_>,
    shader: &SceneShader,
    rect: Rect,
    corner_radius: f32,
    corner_radii: Option<[f32; 4]>,
) {
    // A `time` uniform reads the frame clock (0 for exports), overriding
    // any authored value — see `crate::shader_clock`.
    let clock = shader.uniforms.iter().find(|u| u.name == "motionClock");
    let fixed_time = clock.and_then(|_| {
        shader
            .uniforms
            .iter()
            .find_map(|u| match (u.name.as_str(), u.values.as_slice()) {
                ("sampleTime", [time]) if *time >= 0.0 && time.is_finite() => Some(*time),
                _ => None,
            })
    });
    let motion_only = clock.is_some_and(|u| u.values == [1.0]);
    let time = fixed_time
        .or(shader.sample_time)
        .or_else(|| {
            if motion_only {
                crate::shader_clock::bind_sample_time(&shader.sksl)
            } else {
                crate::shader_clock::bind_time(&shader.sksl)
            }
        })
        .map(|t| [t]);
    if let Some([t]) = time {
        if outside_motion_window(shader, t) {
            return;
        }
    }
    let mut uniforms: Vec<(&str, &[f32])> = shader
        .uniforms
        .iter()
        .filter(|u| time.is_none() || u.name != "time")
        .map(|u| (u.name.as_str(), u.values.as_slice()))
        .collect();
    if let Some(time) = time.as_ref() {
        uniforms.push(("time", time.as_slice()));
    }
    if let Some(radii) = corner_radii {
        cx.backend.fill_round_rect_shader_per_corner(
            rect,
            radii,
            &shader.sksl,
            &uniforms,
            shader.opacity,
            shader.fallback,
        );
    } else {
        cx.backend.fill_round_rect_shader(
            rect,
            corner_radius,
            &shader.sksl,
            &uniforms,
            shader.opacity,
            shader.fallback,
        );
    }
}

/// A preset's `motionWindow` uniform (`[start, end]` seconds) marks where
/// its program can paint at all. Outside it the full-rect pass would only
/// blend transparent pixels, which a timeline playing several full-frame
/// bursts pays for on every frame.
fn outside_motion_window(shader: &SceneShader, time: f32) -> bool {
    shader
        .uniforms
        .iter()
        .find(|u| u.name == "motionWindow")
        .is_some_and(|u| match u.values.as_slice() {
            [start, end] => time < *start || time > *end,
            _ => false,
        })
}

#[cfg(test)]
mod motion_window_tests {
    use super::*;
    use crate::layout_scene::SceneShaderUniform;

    fn shader(window: Option<Vec<f32>>) -> SceneShader {
        SceneShader {
            sample_time: None,
            sksl: String::new(),
            uniforms: window
                .map(|values| {
                    vec![SceneShaderUniform {
                        name: "motionWindow".into(),
                        values,
                    }]
                })
                .unwrap_or_default(),
            opacity: 1.0,
            fallback: crate::Color::BLACK,
        }
    }

    #[test]
    fn skips_only_outside_the_window() {
        let burst = shader(Some(vec![12.0, 13.5]));
        assert!(outside_motion_window(&burst, 11.9));
        assert!(!outside_motion_window(&burst, 12.0));
        assert!(!outside_motion_window(&burst, 13.5));
        assert!(outside_motion_window(&burst, 13.6));
    }

    #[test]
    fn shaders_without_a_window_always_paint() {
        assert!(!outside_motion_window(&shader(None), 99.0));
        assert!(!outside_motion_window(&shader(Some(vec![1.0])), 99.0));
    }
}
