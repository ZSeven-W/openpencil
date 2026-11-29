//! Embedded bitmap image XObjects and vector text run painting for
//! [`crate::pdf_krilla`].

use base64::Engine as _;
use krilla::geom::{Path, PathBuilder, Point, Size, Transform};
use krilla::image::Image as KrillaImage;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use op_editor_ui::layout_scene::{
    SceneImageFit, SceneNode, SceneTextAlign, SceneTextRun, SceneTextVerticalAlign,
};
use op_editor_ui::{Color, Rect};

use super::paint::{draw_stroke_path, norm_f32, to_krilla_rgb};
use super::{bundled_fallback_font, KrillaPdfError, KrillaPdfOptions, LocalRasterError};
use crate::pdf_krilla_geom::normalize_rect;

const TEXT_DEFAULT_FONT_SIZE: f32 = 13.0;
const TEXT_DEFAULT_LINE_HEIGHT_MULT: f32 = 1.25;
const TEXT_DEFAULT_FILL: Color = Color {
    r: 0.08,
    g: 0.08,
    b: 0.08,
    a: 1.0,
};

pub(super) fn draw_png_xobject(
    surface: &mut Surface<'_>,
    png_bytes: &[u8],
    dest_bounds: Rect,
    node_id: &str,
) -> Result<(), KrillaPdfError> {
    let r = normalize_rect(dest_bounds);
    let Some(size) = Size::from_wh(r.size.x, r.size.y) else {
        return Ok(());
    };
    let image = KrillaImage::from_png(png_bytes.to_vec().into(), true).map_err(|reason| {
        KrillaPdfError::RasterFallbackFailed {
            node_id: node_id.to_string(),
            source: LocalRasterError::InvalidPng { reason },
        }
    })?;
    surface.push_transform(&Transform::from_translate(r.origin.x, r.origin.y));
    surface.draw_image(image, size);
    surface.pop();
    Ok(())
}

pub(super) fn draw_embedded_image(
    surface: &mut Surface<'_>,
    node: &SceneNode,
    clip_path: &Path,
    src: &str,
    fit: SceneImageFit,
    opacity: f32,
) {
    let Some(image) = decode_krilla_image(src) else {
        return;
    };
    let r = normalize_rect(node.bounds);
    if r.size.x <= 0.0 || r.size.y <= 0.0 {
        return;
    }
    let (iw, ih) = image.size();
    if iw == 0 || ih == 0 {
        return;
    }
    let (dx, dy, dw, dh) = compute_image_placement(r, iw as f32, ih as f32, fit);
    let Some(size) = Size::from_wh(dw, dh) else {
        return;
    };

    let mut pushes = 0usize;
    let op = opacity.clamp(0.0, 1.0);
    if op < 1.0 {
        surface.push_opacity(norm_f32(op));
        pushes += 1;
    }
    surface.push_clip_path(clip_path, &FillRule::NonZero);
    pushes += 1;
    surface.push_transform(&Transform::from_translate(dx, dy));
    pushes += 1;
    surface.draw_image(image, size);
    for _ in 0..pushes {
        surface.pop();
    }
}

fn compute_image_placement(
    bounds: Rect,
    iw: f32,
    ih: f32,
    fit: SceneImageFit,
) -> (f32, f32, f32, f32) {
    match fit {
        SceneImageFit::Stretch | SceneImageFit::Tile => (
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.x,
            bounds.size.y,
        ),
        SceneImageFit::Fit => {
            let scale = (bounds.size.x / iw).min(bounds.size.y / ih);
            let dw = iw * scale;
            let dh = ih * scale;
            (
                bounds.origin.x + (bounds.size.x - dw) * 0.5,
                bounds.origin.y + (bounds.size.y - dh) * 0.5,
                dw,
                dh,
            )
        }
        SceneImageFit::Fill | SceneImageFit::Crop => {
            let scale = (bounds.size.x / iw).max(bounds.size.y / ih);
            let dw = iw * scale;
            let dh = ih * scale;
            (
                bounds.origin.x + (bounds.size.x - dw) * 0.5,
                bounds.origin.y + (bounds.size.y - dh) * 0.5,
                dw,
                dh,
            )
        }
    }
}

fn decode_krilla_image(src: &str) -> Option<KrillaImage> {
    if let Some(rest) = src.strip_prefix("data:") {
        let (meta, payload) = rest.split_once(',')?;
        if !meta.ends_with(";base64") {
            return None;
        }
        let mime = meta.trim_end_matches(";base64").to_ascii_lowercase();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload.trim())
            .ok()?;
        return image_from_bytes_and_mime(&bytes, &mime);
    }
    let path = std::path::Path::new(src);
    if path.is_file() {
        let bytes = std::fs::read(path).ok()?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            _ => "",
        };
        return image_from_bytes_and_mime(&bytes, mime);
    }
    None
}

fn image_from_bytes_and_mime(bytes: &[u8], mime: &str) -> Option<KrillaImage> {
    let data = bytes.to_vec().into();
    match mime {
        "image/png" => KrillaImage::from_png(data, true).ok(),
        "image/jpeg" | "image/jpg" => KrillaImage::from_jpeg(data, true).ok(),
        "image/webp" => KrillaImage::from_webp(data, true).ok(),
        "image/gif" => KrillaImage::from_gif(data, true).ok(),
        _ => {
            if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
                KrillaImage::from_png(data, true).ok()
            } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                KrillaImage::from_jpeg(data, true).ok()
            } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
                KrillaImage::from_webp(data, true).ok()
            } else {
                None
            }
        }
    }
}

pub(super) fn paint_text_node(
    surface: &mut Surface<'_>,
    node: &SceneNode,
    options: &KrillaPdfOptions<'_>,
) {
    let Some(text) = node.text.as_deref() else {
        return;
    };
    if text.is_empty() {
        return;
    }
    let Some(font) = resolve_font(node, options) else {
        return;
    };
    let r = normalize_rect(node.bounds);
    let base_size = if node.font_size > 0.0 {
        node.font_size
    } else {
        TEXT_DEFAULT_FONT_SIZE
    };
    let line_mult = if node.line_height > 0.0 {
        node.line_height
    } else {
        TEXT_DEFAULT_LINE_HEIGHT_MULT
    };
    let line_h = base_size * line_mult;
    let base_color = node.fill.unwrap_or(TEXT_DEFAULT_FILL);

    // Split text into explicit lines while preserving byte ranges for styled runs.
    let mut lines: Vec<(usize, usize, &str)> = Vec::new();
    let mut offset = 0usize;
    for seg in text.split('\n') {
        let start = offset;
        let end = start + seg.len();
        lines.push((start, end, seg));
        offset = end + 1;
    }

    let total_h = lines.len() as f32 * line_h;
    let start_y = match node.text_vertical_align {
        SceneTextVerticalAlign::Top => r.origin.y + base_size,
        SceneTextVerticalAlign::Middle => {
            r.origin.y + (r.size.y - total_h).max(0.0) * 0.5 + base_size
        }
        SceneTextVerticalAlign::Bottom => r.origin.y + (r.size.y - total_h).max(0.0) + base_size,
    };

    for (line_idx, &(line_start, line_end, line_str)) in lines.iter().enumerate() {
        if line_str.is_empty() {
            continue;
        }
        let baseline_y = start_y + line_idx as f32 * line_h;
        let slices = build_line_run_slices(node, line_start, line_end, base_size, base_color);
        let line_width: f32 = slices
            .iter()
            .map(|s| estimate_text_width(&text[s.start..s.end], s.font_size))
            .sum();
        let mut cursor_x = match node.text_align {
            SceneTextAlign::Left | SceneTextAlign::Justify => r.origin.x,
            SceneTextAlign::Center => r.origin.x + (r.size.x - line_width) * 0.5,
            SceneTextAlign::Right => r.origin.x + r.size.x - line_width,
        };

        for slice in slices {
            let slice_text = &text[slice.start..slice.end];
            if slice_text.is_empty() {
                continue;
            }
            surface.set_fill(Some(Fill {
                paint: to_krilla_rgb(slice.color).into(),
                opacity: norm_f32(slice.color.a),
                rule: FillRule::NonZero,
            }));
            surface.set_stroke(None);
            surface.draw_text(
                Point::from_xy(cursor_x, baseline_y),
                font.clone(),
                slice.font_size,
                slice_text,
                false,
                TextDirection::Auto,
            );

            let advance = estimate_text_width(slice_text, slice.font_size);
            if slice.underline {
                let y = baseline_y + slice.font_size * 0.12;
                draw_decoration_line(surface, cursor_x, y, advance, slice.color, slice.font_size);
            }
            if slice.strikethrough {
                let y = baseline_y - slice.font_size * 0.30;
                draw_decoration_line(surface, cursor_x, y, advance, slice.color, slice.font_size);
            }
            cursor_x += advance;
        }
    }
}

struct LineSlice {
    start: usize,
    end: usize,
    font_size: f32,
    color: Color,
    underline: bool,
    strikethrough: bool,
}

fn build_line_run_slices(
    node: &SceneNode,
    line_start: usize,
    line_end: usize,
    base_size: f32,
    base_color: Color,
) -> Vec<LineSlice> {
    if node.text_runs.is_empty() {
        return vec![LineSlice {
            start: line_start,
            end: line_end,
            font_size: base_size,
            color: base_color,
            underline: node.underline,
            strikethrough: node.strikethrough,
        }];
    }
    let mut slices = Vec::new();
    let mut cursor = line_start;
    for run in &node.text_runs {
        let s = run.start.max(line_start);
        let e = run.end.min(line_end);
        if s >= e {
            continue;
        }
        if s > cursor {
            slices.push(LineSlice {
                start: cursor,
                end: s,
                font_size: base_size,
                color: base_color,
                underline: node.underline,
                strikethrough: node.strikethrough,
            });
        }
        slices.push(slice_from_run(node, run, s, e, base_size, base_color));
        cursor = e;
    }
    if cursor < line_end {
        slices.push(LineSlice {
            start: cursor,
            end: line_end,
            font_size: base_size,
            color: base_color,
            underline: node.underline,
            strikethrough: node.strikethrough,
        });
    }
    slices
}

fn slice_from_run(
    node: &SceneNode,
    run: &SceneTextRun,
    start: usize,
    end: usize,
    base_size: f32,
    base_color: Color,
) -> LineSlice {
    LineSlice {
        start,
        end,
        font_size: if run.font_size > 0.0 {
            run.font_size
        } else {
            base_size
        },
        color: run.fill.unwrap_or(base_color),
        underline: run.underline || node.underline,
        strikethrough: run.strikethrough || node.strikethrough,
    }
}

fn draw_decoration_line(
    surface: &mut Surface<'_>,
    x: f32,
    y: f32,
    width: f32,
    color: Color,
    font_size: f32,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + width, y);
    if let Some(path) = pb.finish() {
        draw_stroke_path(surface, &path, color, (font_size * 0.06).max(0.75));
    }
}

fn estimate_text_width(text: &str, font_size: f32) -> f32 {
    text.chars()
        .map(|c| {
            if c.is_ascii() {
                font_size * 0.54
            } else {
                font_size
            }
        })
        .sum()
}

fn resolve_font(node: &SceneNode, options: &KrillaPdfOptions<'_>) -> Option<Font> {
    if !node.font_family.is_empty() {
        for family in node.font_family.split(',') {
            let key = family
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_ascii_lowercase();
            if let Some(font) = options.fonts.get(&key) {
                return Some(font.clone());
            }
        }
    }
    options.default_font.clone().or_else(bundled_fallback_font)
}
