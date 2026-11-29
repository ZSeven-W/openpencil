//! Export-section paint code split out of
//! `property_panel_sections.rs` to honour the 800-line ceiling
//! (mirrors the `property_panel_fill.rs` split). Contains the
//! Export section itself (two dropdowns + the Export action
//! button) plus the inline scale / format select popups.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel::{EffectSummary, PropertyPanelAction};
use crate::widgets::property_panel_inputs::{
    kit_theme, paint_input_box, paint_popover_card, paint_section_label, paint_surface_pill,
    INPUT_HEIGHT, INPUT_RADIUS, PAD_X,
};
use crate::widgets::property_panel_interactions::InteractionSummary;
use crate::widgets::property_panel_layout::{
    action_button_rects_with_fill_picker, VisibleSections,
};
use crate::widgets::property_panel_sections::PropertyLabels;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, TextLayout};
use jian_kit::{paint_element_into, Button};

/// "1x" / "2x" / "3x" label for a raster export scale.
pub fn export_scale_label(scale: f32) -> &'static str {
    match crate::widgets::export_dialog::scale_index(scale) {
        1 => "1x",
        3 => "3x",
        _ => "2x",
    }
}

/// Paint the Export section: title, a row of two dropdowns (scale +
/// format) and a full-width Export action button below them.
// Paint-context + geometry args threaded through; a struct adds no gain.
#[allow(clippy::too_many_arguments)]
pub fn paint_export_section(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    labels: &PropertyLabels,
    format: op_editor_core::ExportFormat,
    scale: f32,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let mut y = paint_section_label(cx, theme, labels.export, x, y, width);
    let usable_w = width - PAD_X * 2.0;
    let half_w = (usable_w - 8.0) / 2.0;
    // Left dropdown: scale. Right dropdown: format. Clicking either
    // opens its inline select popup (`paint_export_picker`); the
    // full Export modal is reached only via File ▸ Export Image.
    let scale_rect = Rect {
        origin: Point2D::new(x + PAD_X, y),
        size: Point2D::new(half_w, INPUT_HEIGHT),
    };
    let format_rect = Rect {
        origin: Point2D::new(x + PAD_X + half_w + 8.0, y),
        size: Point2D::new(half_w, INPUT_HEIGHT),
    };
    for (trigger_rect, value) in [
        (scale_rect, export_scale_label(scale)),
        (format_rect, format.label()),
    ] {
        paint_input_box(
            cx,
            theme,
            trigger_rect,
            INPUT_RADIUS,
            theme.muted,
            Some((theme.border, 1.0)),
        );
        let value_layout = TextLayout::single_run(
            value,
            "system-ui",
            12.0,
            theme.foreground.to_jian(),
            Point2D::new(0.0, 0.0),
        );
        cx.backend.draw_text(
            &value_layout,
            Point2D::new(trigger_rect.origin.x + 10.0, trigger_rect.origin.y + 19.0),
        );
        draw_icon(
            cx.backend,
            Icon::ChevronDown,
            Point2D::new(
                trigger_rect.origin.x + trigger_rect.size.x - 20.0,
                trigger_rect.origin.y + 8.0,
            ),
            14.0,
            theme.muted_foreground,
            1.4,
        );
    }
    y += INPUT_HEIGHT + 12.0;
    // Export action button — full-width primary `jian-kit` Button.
    let btn = Rect {
        origin: Point2D::new(x + PAD_X, y),
        size: Point2D::new(usable_w, INPUT_HEIGHT),
    };
    let kit = kit_theme(theme, false);
    let export_btn = Button::new("op-prop-export-btn", labels.export)
        .primary()
        .theme(kit);
    let _ = paint_element_into(cx.backend, btn, &kit, export_btn);
    y += INPUT_HEIGHT + 12.0;
    y
}

/// Paint the Export section's inline scale / format select popups.
/// Called by `PropertyPanel::paint` AFTER every section so the
/// popup overlays them. Row geometry comes straight from
/// `action_button_rects_with_fill_picker` — the same walker
/// `hit_test_action` uses — so the painted rows and the clickable
/// hit-rects can never drift apart. `hover` is the row index the
/// cursor is over (within the open picker), or `None`.
#[allow(clippy::too_many_arguments)]
pub fn paint_export_picker(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    panel_rect: Rect,
    visible: VisibleSections,
    effects: &[EffectSummary],
    fills: &[crate::widgets::property_panel::FillSummary],
    interactions: &InteractionSummary,
    scale_open: bool,
    format_open: bool,
    current_scale: f32,
    current_format: op_editor_core::ExportFormat,
    hover: Option<usize>,
) {
    use PropertyPanelAction as A;
    let rects = action_button_rects_with_fill_picker(
        panel_rect,
        visible,
        effects,
        fills,
        interactions,
        false,
        0,
        false,
        false,
        scale_open,
        format_open,
        false,
    );
    if scale_open {
        let rows: Vec<(&str, bool, Rect)> = rects
            .iter()
            .filter_map(|(a, r)| match a {
                A::SetExportScale(s) => Some((
                    export_scale_label(*s),
                    (*s - current_scale).abs() < 0.01,
                    *r,
                )),
                _ => None,
            })
            .collect();
        paint_select_popup(cx, theme, &rows, hover);
    }
    if format_open {
        let rows: Vec<(&str, bool, Rect)> = rects
            .iter()
            .filter_map(|(a, r)| match a {
                A::SetExportFormat(f) => Some((f.label(), *f == current_format, *r)),
                _ => None,
            })
            .collect();
        paint_select_popup(cx, theme, &rows, hover);
    }
}

/// Paint a select-popup background enclosing `rows` plus one label
/// per row. The active row is tinted + check-marked; the `hover`
/// row gets a lighter wash.
fn paint_select_popup(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rows: &[(&str, bool, Rect)],
    hover: Option<usize>,
) {
    let Some(bg) = export_picker_popup_rect(rows.iter().map(|(_, _, rect)| *rect)) else {
        return;
    };
    paint_popover_card(cx, theme, bg, 8.0);
    for (i, (label, active, row)) in rows.iter().enumerate() {
        // Active selection wins over hover (stronger tint); a plain
        // hovered row gets the lighter `accent` wash.
        let wash = if *active {
            Some(theme.row_selected_primary)
        } else if hover == Some(i) {
            Some(theme.accent)
        } else {
            None
        };
        if let Some(color) = wash {
            let sel = Rect {
                origin: Point2D::new(row.origin.x + 2.0, row.origin.y + 2.0),
                size: Point2D::new(row.size.x - 4.0, row.size.y - 4.0),
            };
            paint_surface_pill(cx, theme, sel, 6.0, color);
        }
        let text_color = if *active {
            theme.primary
        } else {
            theme.foreground
        };
        let lbl = TextLayout::single_run(
            label,
            "system-ui",
            12.0,
            (text_color).to_jian(),
            Point2D::new(0.0, 0.0),
        );
        cx.backend
            .draw_text(&lbl, Point2D::new(row.origin.x + 12.0, row.origin.y + 20.0));
        if *active {
            draw_icon(
                cx.backend,
                Icon::Check,
                Point2D::new(row.origin.x + row.size.x - 22.0, row.origin.y + 7.0),
                14.0,
                theme.primary,
                1.6,
            );
        }
    }
}

/// Popup chrome enclosing an Export picker's option rows. Paint and
/// host-facing containment both use this helper so the 4px horizontal
/// and 6px vertical chrome padding cannot drift away from the row walk.
pub(crate) fn export_picker_popup_rect(mut rows: impl Iterator<Item = Rect>) -> Option<Rect> {
    let first = rows.next()?;
    let last = rows.last().unwrap_or(first);
    Some(Rect {
        origin: Point2D::new(first.origin.x - 4.0, first.origin.y - 6.0),
        size: Point2D::new(
            first.size.x + 8.0,
            (last.origin.y + last.size.y) - (first.origin.y - 6.0) + 6.0,
        ),
    })
}
