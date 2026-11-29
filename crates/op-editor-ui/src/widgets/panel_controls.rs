//! The gallery panels' shared control chrome: a segmented control, a chip,
//! and a filled button.
//!
//! Three painters, one vocabulary. Before this the Asset Center drew its own
//! tab pills, its own filter pills, its own card buttons and its own
//! generate button, each with its own idea of what "selected" and "hovered"
//! look like — so the panel had four selection idioms and a user had to
//! learn which one they were looking at.
//!
//! Geometry and paint are split the way the rest of the panel splits them:
//! [`segment_rects`] is the single source both paint and hit-testing read,
//! because a segment drawn from one set of numbers and pressed from another
//! is how a control ends up half a pixel from where it looks.

use crate::theme::Theme;
use crate::widgets::button::{kit_theme, paint_kit_surface};
use crate::widgets::panel_control_metrics::{
    control_fill, mix, CHIP_LABEL_SIZE, CHIP_PAD_X, CHIP_RADIUS, SEGMENT_MIN_W, SEGMENT_TRACK_PAD,
};
use crate::widgets::prompt_center_panel::estimated_text_width;
use crate::widgets::text_metrics::{fit_chrome, measure_chrome};
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, TextLayout};
use jian_kit::{SegmentItem, SegmentedControl};

/// Track width for a segmented control of `count` segments each `segment_w`
/// wide. Segments are seam to seam — the track's padding is the only gap.
pub(crate) fn segment_track_width(count: usize, segment_w: f32) -> f32 {
    count.max(1) as f32 * segment_w + SEGMENT_TRACK_PAD * 2.0
}

/// The segment rects inside `track`, left to right.
///
/// No gap between them by design: the seam is where a segmented control
/// differs from a row of buttons, and it is what makes the filled segment
/// read as a selection sliding along a trough rather than as one button
/// being on while its neighbour is off.
pub(crate) fn segment_rects(track: Rect, count: usize) -> Vec<Rect> {
    let count = count.max(1);
    let inner_w = (track.size.x - SEGMENT_TRACK_PAD * 2.0).max(0.0);
    let segment_w = inner_w / count as f32;
    (0..count)
        .map(|index| {
            Rect::xywh(
                track.origin.x + SEGMENT_TRACK_PAD + index as f32 * segment_w,
                track.origin.y + SEGMENT_TRACK_PAD,
                segment_w,
                (track.size.y - SEGMENT_TRACK_PAD * 2.0).max(0.0),
            )
        })
        .collect()
}

/// Segment width that fits the longest of `labels`, never below
/// [`SEGMENT_MIN_W`].
///
/// Equal widths, sized to the longest label: the selection then travels a
/// constant distance, and a group whose labels differ in length does not
/// look like it was laid out by accident.
///
/// Measured on the shared estimate rather than through a backend because
/// this is geometry — hit-testing runs with no painter in hand, and paint
/// and hit-test disagreeing about where a segment is defeats the point of
/// having one rect function.
pub(crate) fn segment_width_for(labels: &[&str]) -> f32 {
    labels
        .iter()
        .map(|label| estimated_text_width(label, CHIP_LABEL_SIZE) + CHIP_PAD_X * 2.0)
        .fold(SEGMENT_MIN_W, f32::max)
}

/// One segment's pointer state, as the caller knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SegmentState {
    pub(crate) selected: bool,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
}

/// Build a retained [`jian_kit::SegmentedControl`] styled from an OpenPencil [`Theme`].
#[allow(dead_code)]
pub(crate) fn build_kit_segmented_control(
    id: &'static str,
    accessible_label: &str,
    labels: &[&str],
    selected_index: usize,
    theme: &Theme,
) -> SegmentedControl {
    let items = labels
        .iter()
        .enumerate()
        .map(|(idx, lbl)| SegmentItem::new(format!("{id}-{idx}"), *lbl))
        .collect();
    SegmentedControl::new(id, accessible_label, items, selected_index).theme(kit_theme(theme))
}

/// Paint a segmented control through `jian-kit`'s `paint_element_into` bridge:
/// a low-contrast trough with one filled segment.
pub(crate) fn paint_segmented_control(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    track: Rect,
    labels: &[&str],
    states: &[SegmentState],
) {
    paint_kit_surface(
        cx.backend,
        theme,
        track,
        track.size.y / 2.0,
        Some(track_color(theme)),
        None,
    );
    for ((rect, label), state) in segment_rects(track, labels.len())
        .into_iter()
        .zip(labels.iter())
        .zip(states.iter())
    {
        let color = if state.selected {
            paint_kit_surface(
                cx.backend,
                theme,
                rect,
                CHIP_RADIUS,
                Some(control_fill(theme.primary, state.hovered, state.pressed)),
                None,
            );
            theme.primary_foreground
        } else {
            if state.hovered || state.pressed {
                paint_kit_surface(
                    cx.backend,
                    theme,
                    rect,
                    CHIP_RADIUS,
                    Some(theme.button_hover),
                    None,
                );
            }
            theme.muted_foreground
        };
        paint_centered_label(cx, rect, label, color);
    }
}

/// The trough behind a segmented control.
fn track_color(theme: &Theme) -> Color {
    mix(theme.muted, theme.background, 0.35)
}

/// A filter/action chip painted via `jian-kit`'s `paint_element_into` bridge.
pub(crate) fn paint_panel_chip(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    label: &str,
    state: SegmentState,
) {
    let color = if state.selected {
        paint_kit_surface(
            cx.backend,
            theme,
            rect,
            CHIP_RADIUS,
            Some(control_fill(theme.primary, state.hovered, state.pressed)),
            None,
        );
        theme.primary_foreground
    } else {
        paint_kit_surface(
            cx.backend,
            theme,
            rect,
            CHIP_RADIUS,
            Some(control_fill(theme.secondary, state.hovered, state.pressed)),
            Some((theme.border, 1.0)),
        );
        if state.hovered || state.pressed {
            theme.foreground
        } else {
            theme.muted_foreground
        }
    };
    paint_centered_label(cx, rect, label, color);
}

/// Everything a labelled button needs beyond the theme it paints against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ButtonSpec<'a> {
    pub(crate) rect: Rect,
    pub(crate) radius: f32,
    pub(crate) label: &'a str,
    pub(crate) label_size: f32,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
}

/// A filled button carrying the panel's accent, painted via `jian-kit`.
pub(crate) fn paint_accent_button(cx: &mut PaintCx<'_>, theme: &Theme, spec: ButtonSpec<'_>) {
    paint_kit_surface(
        cx.backend,
        theme,
        spec.rect,
        spec.radius,
        Some(control_fill(theme.primary, spec.hovered, spec.pressed)),
        None,
    );
    paint_label(
        cx,
        spec.rect,
        spec.label,
        spec.label_size,
        theme.primary_foreground,
    );
}

/// A bordered neutral button, painted via `jian-kit`.
pub(crate) fn paint_neutral_button(cx: &mut PaintCx<'_>, theme: &Theme, spec: ButtonSpec<'_>) {
    paint_kit_surface(
        cx.backend,
        theme,
        spec.rect,
        spec.radius,
        Some(control_fill(theme.card, spec.hovered, spec.pressed)),
        Some((theme.border, 1.0)),
    );
    paint_label(cx, spec.rect, spec.label, spec.label_size, theme.foreground);
}

fn paint_centered_label(cx: &mut PaintCx<'_>, rect: Rect, label: &str, color: Color) {
    paint_label(cx, rect, label, CHIP_LABEL_SIZE, color);
}

fn paint_label(cx: &mut PaintCx<'_>, rect: Rect, label: &str, size: f32, color: Color) {
    let budget = (rect.size.x - 10.0).max(0.0);
    let label = fit_chrome(cx.backend, label, budget, size);
    let width = measure_chrome(cx.backend, &label, size);
    let layout = TextLayout::single_run(
        &label,
        crate::widgets::text_metrics::CHROME_FONT_FAMILY,
        size,
        color.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(
        &layout,
        Point2D::new(
            rect.origin.x + ((rect.size.x - width) / 2.0).max(4.0),
            jian_widgets::centered_text_baseline_y(rect, size),
        ),
    );
}

#[cfg(test)]
#[path = "panel_controls_tests.rs"]
mod panel_controls_tests;
