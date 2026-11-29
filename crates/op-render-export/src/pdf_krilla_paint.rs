//! Pure-Rust vector fill, gradient, stroke, and blend-mode helpers for
//! [`crate::pdf_krilla`].

use krilla::blend::BlendMode as KrillaBlendMode;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Transform};
use krilla::num::NormalizedF32;
use krilla::paint::{
    Fill, FillRule, LineCap, LineJoin, LinearGradient, Paint, RadialGradient, SpreadMethod, Stop,
    Stroke,
};
use krilla::surface::Surface;
use op_editor_ui::layout_scene::{
    NodeKind, SceneFillLayer, SceneGradient, SceneGradientStop, SceneNode, SceneStroke,
};
use op_editor_ui::{Color, ImageBlendMode, Rect};

use super::media::{draw_embedded_image, paint_text_node};
use super::KrillaPdfOptions;
use crate::pdf_krilla_geom::{
    ellipse_path, normalize_rect, rounded_rect_path, shape_path_for_node, stroke_aligned_rect,
};

pub(super) fn paint_own_fill(
    surface: &mut Surface<'_>,
    node: &SceneNode,
    options: &KrillaPdfOptions<'_>,
) {
    match &node.kind {
        NodeKind::Group | NodeKind::Line => {}
        NodeKind::Text => paint_text_node(surface, node, options),
        _ => {
            let Some(path) = shape_path_for_node(node) else {
                return;
            };
            let rule = if node.even_odd_fill {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            };
            if !node.fill_layers.is_empty() {
                let node_opacity = node.opacity.clamp(0.0, 1.0);
                for layer in node.fill_layers.iter().rev() {
                    paint_fill_layer(surface, node, &path, rule, layer, node_opacity);
                }
            } else if let Some(src) = node.image_src.as_deref() {
                draw_embedded_image(surface, node, &path, src, node.image_fit, node.opacity);
            } else if let Some(gradient) = &node.gradient {
                paint_gradient_fill(surface, &path, rule, gradient, node.bounds, 1.0);
            } else if let Some(shader) = &node.shader {
                let mut c = shader.fallback;
                c.a *= shader.opacity.clamp(0.0, 1.0);
                draw_solid_fill(surface, &path, rule, c);
            } else if let Some(color) = node.fill {
                draw_solid_fill(surface, &path, rule, color);
            }
        }
    }
}

fn paint_fill_layer(
    surface: &mut Surface<'_>,
    node: &SceneNode,
    path: &Path,
    rule: FillRule,
    layer: &SceneFillLayer,
    node_opacity: f32,
) {
    let blend = layer.blend_mode();
    let pushed_blend = blend != ImageBlendMode::Normal;
    if pushed_blend {
        surface.push_blend_mode(map_blend_mode(blend));
    }
    match layer {
        SceneFillLayer::Solid { color, .. } => {
            let mut c = *color;
            c.a *= node_opacity;
            draw_solid_fill(surface, path, rule, c);
        }
        SceneFillLayer::Gradient { gradient, .. } => {
            paint_gradient_fill(surface, path, rule, gradient, node.bounds, node_opacity);
        }
        SceneFillLayer::Shader { shader, .. } => {
            let mut c = shader.fallback;
            c.a *= shader.opacity.clamp(0.0, 1.0) * node_opacity;
            draw_solid_fill(surface, path, rule, c);
        }
        SceneFillLayer::Image {
            src, fit, opacity, ..
        } => {
            draw_embedded_image(surface, node, path, src, *fit, *opacity * node_opacity);
        }
    }
    if pushed_blend {
        surface.pop();
    }
}

fn draw_solid_fill(surface: &mut Surface<'_>, path: &Path, rule: FillRule, color: Color) {
    if color.a <= 0.0 {
        return;
    }
    surface.set_fill(Some(Fill {
        paint: to_krilla_rgb(color).into(),
        opacity: norm_f32(color.a),
        rule,
    }));
    surface.set_stroke(None);
    surface.draw_path(path);
}

fn paint_gradient_fill(
    surface: &mut Surface<'_>,
    path: &Path,
    rule: FillRule,
    gradient: &SceneGradient,
    bounds: Rect,
    extra_opacity: f32,
) {
    let r = normalize_rect(bounds);
    match gradient {
        SceneGradient::Linear {
            angle_deg,
            opacity,
            stops,
        } => {
            let krilla_stops = map_stops(stops, opacity * extra_opacity);
            if krilla_stops.is_empty() {
                return;
            }
            let angle = (angle_deg - 90.0).to_radians();
            let cx = r.origin.x + r.size.x * 0.5;
            let cy = r.origin.y + r.size.y * 0.5;
            let dx = angle.cos() * r.size.x * 0.5;
            let dy = angle.sin() * r.size.y * 0.5;
            let lg = LinearGradient {
                x1: cx - dx,
                y1: cy - dy,
                x2: cx + dx,
                y2: cy + dy,
                transform: Transform::identity(),
                spread_method: SpreadMethod::Pad,
                stops: krilla_stops,
                anti_alias: true,
            };
            surface.set_fill(Some(Fill {
                paint: Paint::from(lg),
                opacity: NormalizedF32::ONE,
                rule,
            }));
            surface.set_stroke(None);
            surface.draw_path(path);
        }
        SceneGradient::Radial {
            cx,
            cy,
            radius,
            opacity,
            stops,
        } => {
            let krilla_stops = map_stops(stops, opacity * extra_opacity);
            if krilla_stops.is_empty() {
                return;
            }
            let center_x = r.origin.x + r.size.x * cx.clamp(0.0, 1.0);
            let center_y = r.origin.y + r.size.y * cy.clamp(0.0, 1.0);
            let outer = (r.size.x.max(r.size.y) * radius.clamp(0.0, 1.0)).max(0.01);
            let rg = RadialGradient {
                fx: center_x,
                fy: center_y,
                fr: 0.0,
                cx: center_x,
                cy: center_y,
                cr: outer,
                transform: Transform::identity(),
                spread_method: SpreadMethod::Pad,
                stops: krilla_stops,
                anti_alias: true,
            };
            surface.set_fill(Some(Fill {
                paint: Paint::from(rg),
                opacity: NormalizedF32::ONE,
                rule,
            }));
            surface.set_stroke(None);
            surface.draw_path(path);
        }
        SceneGradient::Mesh {
            colors, opacity, ..
        } => {
            // Vector fallback when no local_raster callback is attached.
            if let Some(&first) = colors.first() {
                let mut c = first;
                c.a *= opacity.clamp(0.0, 1.0) * extra_opacity.clamp(0.0, 1.0);
                draw_solid_fill(surface, path, rule, c);
            }
        }
    }
}

fn map_stops(stops: &[SceneGradientStop], opacity: f32) -> Vec<Stop> {
    let op = opacity.clamp(0.0, 1.0);
    stops
        .iter()
        .map(|s| Stop {
            offset: norm_f32(s.offset),
            color: to_krilla_rgb(s.color).into(),
            opacity: norm_f32(s.color.a * op),
        })
        .collect()
}

pub(super) fn paint_own_stroke(surface: &mut Surface<'_>, node: &SceneNode) {
    if matches!(node.kind, NodeKind::Line) {
        let (color, width) = match node.stroke {
            Some(s) => (s.color, s.width),
            None => (node.fill.unwrap_or(Color::BLACK), 1.5),
        };
        if let Some(path) = shape_path_for_node(node) {
            draw_stroke_path(surface, &path, color, width);
        }
        return;
    }

    let Some(stroke) = node.stroke else {
        // Open handle-free paths without stroke fall back to a 1.5px stroke.
        if matches!(node.kind, NodeKind::Path) && node.svg_path.is_none() && !node.path_closed {
            if let Some(path) = shape_path_for_node(node) {
                draw_stroke_path(surface, &path, node.fill.unwrap_or(Color::BLACK), 1.5);
            }
        }
        return;
    };

    if let Some(sides) = stroke.sides {
        paint_sided_rect_stroke(surface, node.bounds, stroke, sides);
        return;
    }
    if stroke.width <= 0.0 || stroke.color.a <= 0.0 {
        return;
    }

    let stroke_path = match &node.kind {
        NodeKind::Rect | NodeKind::Frame => {
            let aligned = stroke_aligned_rect(node.bounds, stroke.width, stroke.align);
            rounded_rect_path(aligned, node.corner_radius, node.corner_radii)
        }
        NodeKind::Ellipse => {
            let aligned = stroke_aligned_rect(node.bounds, stroke.width, stroke.align);
            ellipse_path(
                aligned,
                node.arc_start_angle,
                node.arc_sweep_angle,
                node.arc_inner_radius,
            )
        }
        _ => shape_path_for_node(node),
    };
    if let Some(path) = stroke_path {
        draw_stroke_path(surface, &path, stroke.color, stroke.width);
    }
}

fn paint_sided_rect_stroke(
    surface: &mut Surface<'_>,
    bounds: Rect,
    stroke: SceneStroke,
    sides: [f32; 4],
) {
    let r = normalize_rect(bounds);
    let (x0, y0, x1, y1) = (
        r.origin.x,
        r.origin.y,
        r.origin.x + r.size.x,
        r.origin.y + r.size.y,
    );
    let [top, right, bottom, left] = sides;
    let edges = [
        (top, (x0, y0 + top * 0.5), (x1, y0 + top * 0.5)),
        (right, (x1 - right * 0.5, y0), (x1 - right * 0.5, y1)),
        (bottom, (x0, y1 - bottom * 0.5), (x1, y1 - bottom * 0.5)),
        (left, (x0 + left * 0.5, y0), (x0 + left * 0.5, y1)),
    ];
    for (w, (ax, ay), (bx, by)) in edges {
        if w > 0.0 {
            let mut pb = PathBuilder::new();
            pb.move_to(ax, ay);
            pb.line_to(bx, by);
            if let Some(p) = pb.finish() {
                draw_stroke_path(surface, &p, stroke.color, w);
            }
        }
    }
}

pub(super) fn draw_stroke_path(surface: &mut Surface<'_>, path: &Path, color: Color, width: f32) {
    if width <= 0.0 || color.a <= 0.0 {
        return;
    }
    surface.set_fill(None);
    surface.set_stroke(Some(Stroke {
        paint: to_krilla_rgb(color).into(),
        width,
        miter_limit: 4.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        opacity: norm_f32(color.a),
        dash: None,
    }));
    surface.draw_path(path);
}

pub(super) fn to_krilla_rgb(color: Color) -> rgb::Color {
    rgb::Color::new(
        (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub(super) fn norm_f32(v: f32) -> NormalizedF32 {
    let clamped = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        1.0
    };
    NormalizedF32::new(clamped).unwrap_or(NormalizedF32::ONE)
}

pub(super) fn map_blend_mode(mode: ImageBlendMode) -> KrillaBlendMode {
    match mode {
        ImageBlendMode::Normal => KrillaBlendMode::Normal,
        ImageBlendMode::Darken => KrillaBlendMode::Darken,
        ImageBlendMode::Multiply => KrillaBlendMode::Multiply,
        ImageBlendMode::Screen => KrillaBlendMode::Screen,
        ImageBlendMode::Overlay => KrillaBlendMode::Overlay,
        ImageBlendMode::Lighten => KrillaBlendMode::Lighten,
        ImageBlendMode::Difference => KrillaBlendMode::Difference,
        ImageBlendMode::Hue => KrillaBlendMode::Hue,
        ImageBlendMode::Saturation => KrillaBlendMode::Saturation,
        ImageBlendMode::Color => KrillaBlendMode::Color,
        ImageBlendMode::Luminosity => KrillaBlendMode::Luminosity,
        ImageBlendMode::SoftLight => KrillaBlendMode::SoftLight,
        ImageBlendMode::ColorDodge => KrillaBlendMode::ColorDodge,
        ImageBlendMode::ColorBurn => KrillaBlendMode::ColorBurn,
        ImageBlendMode::HardLight => KrillaBlendMode::HardLight,
        ImageBlendMode::Exclusion => KrillaBlendMode::Exclusion,
    }
}
